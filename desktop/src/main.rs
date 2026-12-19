mod json_form;
mod list_ui;
mod motion;
mod notice_history;
mod scene_files;
mod scene_view;
mod shell;
mod workspace;
use eframe::egui;
use std::path::PathBuf;
use tools_desktop::{Document, Editor};

struct App {
    root: Option<PathBuf>,
    editor: Editor,
    files: Vec<String>,
    document: Option<Document>,
    status: String,
    notices: notice_history::NoticeHistory,
    home: bool,
    home_query: String,
    navigation_visible: bool,
    files_visible: bool,
    preferences: serde_json::Value,
    reveal_file: bool,
    waves: quest_view::WaveEditor,
    quest_catalog: quest_catalog::QuestCatalog,
    generator: quest_generator_view::Generator,
    formations: formation_view::FormationEditor,
    master: master_view::MasterEditor,
    effects: effects_view::EffectsEditor,
    scene: scene_view::SceneEditor,
    scene_files: scene_files::SceneFiles,
    gacha: editors::gacha::GachaEditor,
    routes: quests::quest_routes::RouteEditor,
    motion: motion::MotionEditor,
    dictionary: dictionary_view::DictionaryView,
    atlas: atlas_view::AtlasView,
    publication: publication_view::PublicationPanel,
    draft_due: Option<(String, std::time::Instant)>,
    new_name: String,
    shortcut_help: bool,
    tool_search: bool,
    tool_query: String,
    file_list: list_ui::ListState,
    tool_list: list_ui::ListState,
    focus_tool_search: bool,
    file_search: String,
    focus_file_search: bool,
    focus_home_search: bool,
    publication_open: bool,
    generator_open: bool,
    quest_catalog_open: bool,
    source_open: bool,
    effects_open: bool,
}

impl App {
    fn new() -> Self {
        Self {
            root: None,
            editor: Editor::Quest,
            files: vec![],
            document: None,
            status: String::new(),
            notices: Default::default(),
            home: false,
            home_query: String::new(),
            navigation_visible: true,
            files_visible: true,
            preferences: serde_json::json!({"version":1,"tool":"home","files":{}}),
            reveal_file: false,
            waves: Default::default(),
            quest_catalog: Default::default(),
            generator: Default::default(),
            formations: Default::default(),
            master: Default::default(),
            effects: Default::default(),
            scene: Default::default(),
            scene_files: Default::default(),
            gacha: Default::default(),
            routes: Default::default(),
            motion: Default::default(),
            dictionary: Default::default(),
            atlas: Default::default(),
            publication: Default::default(),
            draft_due: None,
            new_name: String::new(),
            shortcut_help: false,
            tool_search: false,
            tool_query: String::new(),
            file_list: Default::default(),
            tool_list: Default::default(),
            focus_tool_search: false,
            file_search: String::new(),
            focus_file_search: false,
            focus_home_search: false,
            publication_open: false,
            generator_open: false,
            quest_catalog_open: false,
            source_open: false,
            effects_open: false,
        }
    }

    fn refresh(&mut self) {
        self.files.clear();
        if let Some(root) = &self.root {
            if self.editor == Editor::Atlas {
                if let Err(error) = self.atlas.refresh_browser(root) {
                    self.status = error;
                }
                return;
            }
            match self.editor.files(root) {
                Ok(files) => self.files = files,
                Err(error) => self.status = error,
            }
            if self.editor == Editor::Quest
                && let Err(error) = self.quest_catalog.reload(root)
            {
                self.status = error;
            }
        }
    }

    fn dirty(&self) -> bool {
        self.document.as_ref().is_some_and(Document::dirty) || self.effects.dirty()
    }

    fn allow_leave(&mut self) -> bool {
        if let Some(document) = &self.document
            && document.editor == Editor::Formation
            && document.dirty()
        {
            return match document.save_draft() {
                Ok(()) => true,
                Err(error) => {
                    rfd::MessageDialog::new()
                        .set_title("編成の自動保存に失敗しました")
                        .set_description(&error)
                        .show();
                    false
                }
            };
        }
        if !self.dirty() {
            return true;
        }
        match rfd::MessageDialog::new()
            .set_title("未保存の変更")
            .set_description(
                "変更を保存しますか？
はい：保存して移動
いいえ：変更を破棄
キャンセル：編集を続ける",
            )
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.save_before_leaving(),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }

    fn save_before_leaving(&mut self) -> bool {
        let result = (|| -> Result<(), String> {
            let document = self.document.as_mut().ok_or("保存対象の文書がありません")?;
            self.effects.save_pending(document)?;
            if document.dirty() {
                document.save(&tools_desktop::backup_stamp()?)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = "保存しました".into();
                self.refresh();
                true
            }
            Err(error) => {
                self.status = error;
                false
            }
        }
    }

    fn adopt_document(&mut self, document: Document) {
        self.document = Some(document);
        self.effects = Default::default();
        self.source_open = false;
        self.effects_open = false;
        self.draft_due = None;
        self.status.clear();
    }

    fn change_editor(&mut self, editor: Editor) {
        if !self.home && editor == self.editor || !self.allow_leave() {
            return;
        }
        self.remember_workspace();
        self.home = false;
        self.editor = editor;
        self.reset_tool();
        self.refresh();
        self.open_preferred_document();
        self.files_visible =
            !(self.document.is_some() && tools_desktop::master::name(editor).is_some());
    }

    fn reset_tool(&mut self) {
        self.effects = Default::default();
        self.draft_due = None;
        self.document = None;
        self.scene.stop_audio();
        self.file_search.clear();
        self.focus_file_search = false;
        self.file_list = Default::default();
        self.source_open = false;
        self.effects_open = false;
        self.generator_open = false;
        self.quest_catalog_open = false;
        self.new_name.clear();
        self.reveal_file = false;
    }

    fn go_home(&mut self) {
        if !self.home && self.allow_leave() {
            self.remember_workspace();
            self.reset_tool();
            self.home = true;
            self.home_query.clear();
        }
    }

    fn open_preferred_document(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        let editor = self.editor;
        if editor == Editor::Formation {
            self.formations = Default::default();
            match Document::open_or_new_fixed(root, editor, "") {
                Ok(mut document) => {
                    match document.has_draft() {
                        Ok(true) => match document.restore_draft() {
                            Ok(()) => self.status = "編成の自動保存を復元しました。".into(),
                            Err(error) => self.status = error,
                        },
                        Ok(false) => self.status.clear(),
                        Err(error) => self.status = error,
                    }
                    self.document = Some(document);
                }
                Err(error) => self.status = error,
            }
            return;
        }
        let remembered = self.preferences["files"][editor.label()]
            .as_str()
            .filter(|path| self.files.iter().any(|file| file == path));
        let standard = tools_desktop::master::name(editor)
            .and_then(|kind| tools_core::tool_catalog::default_master_path(kind).ok());
        let preferred = remembered
            .or_else(|| {
                standard
                    .as_deref()
                    .filter(|path| self.files.iter().any(|file| file == path))
            })
            .or_else(|| {
                (tools_desktop::master::name(editor).is_some() && self.files.len() == 1)
                    .then(|| self.files[0].as_str())
            });
        let result = if let Some(file) = preferred {
            Some(Document::open(root, editor, file))
        } else {
            match editor {
                Editor::QuestRoutes => Some(Document::open_or_new_fixed(root, editor, "")),
                Editor::Gacha => Some(Document::open_or_new_fixed(root, editor, "rare")),
                Editor::Motion if self.files.is_empty() => {
                    self.new_name = "battle_motion_project".into();
                    None
                }
                Editor::Motion => self
                    .files
                    .first()
                    .map(|file| Document::open(root, editor, file)),
                _ => None,
            }
        };
        if let Some(result) = result {
            match result {
                Ok(document) => {
                    if editor == Editor::Scene {
                        self.scene_files.folder =
                            Some(tools_desktop::scene_catalog::folder(&document.file).into());
                    }
                    self.document = Some(document);
                    self.reveal_file = true;
                    self.status.clear();
                }
                Err(error) => self.status = error,
            }
        }
    }

    fn restore_workspace(&mut self) {
        if let Some(root) = &self.root {
            match workspace::preferences(root) {
                Ok(value) => self.preferences = value,
                Err(error) => {
                    self.status = format!("作業画面の設定を読み込めませんでした。{error}")
                }
            }
        }
        self.home = true;
        let editor = Editor::ALL
            .into_iter()
            .find(|editor| self.preferences["tool"] == editor.label());
        let folder = self.preferences["scene_folder"]
            .as_str()
            .unwrap_or_default();
        if tools_desktop::scene_catalog::destination(folder, "sample").is_ok() {
            self.scene_files.folder = Some(folder.into());
        }
        let files_visible = self.preferences["file_panel"].as_bool().unwrap_or(true);
        self.navigation_visible = self.preferences["navigation"].as_bool().unwrap_or(true);
        if let Some(editor) = editor {
            self.home = false;
            self.editor = editor;
            self.refresh();
            self.open_preferred_document();
            self.files_visible =
                files_visible || self.document.is_none() && self.editor != Editor::Dictionary;
        }
    }

    fn remember_workspace(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        let mut next = self.preferences.clone();
        next["tool"] = serde_json::json!(if self.home {
            "home"
        } else {
            self.editor.label()
        });
        next["navigation"] = serde_json::json!(self.navigation_visible);
        next["file_panel"] = serde_json::json!(self.files_visible);
        next["scene_folder"] =
            serde_json::json!(self.scene_files.folder.as_deref().unwrap_or_default());
        if let Some(document) = &self.document
            && self.files.contains(&document.file)
        {
            next["files"][document.editor.label()] = serde_json::json!(document.file);
        }
        if next != self.preferences {
            if let Err(error) = workspace::save_preferences(root, &next) {
                self.status = format!("作業画面の設定を保存できませんでした。{error}");
            }
            self.preferences = next;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.shortcut_windows(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_leave() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.menu(ctx);
        self.files_panel(ctx);
        egui::TopBottomPanel::bottom("status")
            .exact_height(28.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if !self.status.is_empty() && ui.button("閉じる").clicked() {
                        self.status.clear();
                    }
                    let response = ui
                        .add(
                            egui::Label::new(&self.status)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&self.status);
                    if response.clicked() {
                        self.notices.open = true;
                    }
                });
            });
        self.document_panel(ctx);
        if let Some((file, due)) = &self.draft_due {
            if let Some(document) = &self.document
                && document.file == *file
                && document.dirty()
            {
                if std::time::Instant::now() >= *due {
                    if let Err(error) = document.save_draft() {
                        self.status = error;
                    }
                    self.draft_due = None;
                } else {
                    ctx.request_repaint_after(
                        due.saturating_duration_since(std::time::Instant::now()),
                    );
                }
            } else {
                self.draft_due = None;
            }
        }
        self.remember_workspace();
        self.notices.record(&self.status);
        self.notices.show(ctx);
    }
}

fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--export-public") {
        match tools_desktop::publication::export_command(args) {
            Ok(count) => println!("{count}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    eframe::run_native(
        "Tools",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Wgpu,
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1480.0, 920.0])
                .with_min_inner_size([960.0, 640.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            configure_fonts(&creation.egui_ctx);
            configure_style(&creation.egui_ctx);
            let mut app = App::new();
            let source_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("Tools source root");
            match std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|exe| workspace::prepare(&workspace::application_root(&exe, source_root)))
            {
                Ok(root) => {
                    if let Err(error) = tools_desktop::scene_graph::initialize(&root) {
                        app.status = error;
                        app.notices.record(&app.status);
                    }
                    app.root = Some(root);
                    app.restore_workspace();
                }
                Err(error) => app.status = error,
            }
            Ok(Box::new(app))
        }),
    )
}

fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let color = egui::Color32::from_rgb;
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = color(18, 24, 36);
    style.visuals.window_fill = color(27, 41, 61);
    style.visuals.extreme_bg_color = color(16, 23, 34);
    style.visuals.faint_bg_color = color(29, 41, 60);
    style.visuals.widgets.inactive.bg_fill = color(35, 48, 68);
    style.visuals.widgets.inactive.weak_bg_fill = color(35, 48, 68);
    style.visuals.widgets.hovered.bg_fill = color(39, 57, 77);
    style.visuals.widgets.hovered.weak_bg_fill = color(39, 57, 77);
    style.visuals.widgets.active.bg_fill = color(41, 73, 106);
    style.visuals.selection.bg_fill = color(37, 76, 114);
    style.visuals.selection.stroke.color = color(120, 192, 255);
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    ctx.set_style(style);
}

fn configure_fonts(ctx: &egui::Context) {
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("WINDIR") {
        let path = PathBuf::from(windows).join("Fonts").join("meiryo.ttc");
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            let name = "system-japanese".to_owned();
            fonts
                .font_data
                .insert(name.clone(), egui::FontData::from_owned(bytes).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
            ctx.set_fonts(fonts);
        }
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

#[cfg(test)]
mod editor_tests {
    use super::*;
    use std::fs;
    #[test]
    fn retired_scene_version_is_rejected_without_rewriting_the_file() {
        let root = std::env::temp_dir().join(format!("tools-retired-scene-{}", std::process::id()));
        fs::create_dir_all(root.join("out/scene")).unwrap();
        fs::create_dir_all(root.join("assets/.scene_generated")).unwrap();
        let file = "out/scene/sample.json";
        for version in [1, 3] {
            let raw =
                serde_json::json!({"version":version,"scene":"sample","assets":{}}).to_string();
            fs::write(root.join(file), &raw).unwrap();
            assert!(Document::open(&root, Editor::Scene, file).is_err());
            assert_eq!(fs::read_to_string(root.join(file)).unwrap(), raw);
        }
        let current = Document::new_document(&root, Editor::Scene, "current").unwrap();
        fs::write(root.join(&current.file), &current.text).unwrap();
        assert!(Document::open(&root, Editor::Scene, &current.file).is_ok());
        fs::write(root.join("assets/.scene_generated/old.png"), b"old").unwrap();
        fs::write(root.join("assets/current.png"), b"current").unwrap();
        assert_eq!(
            tools_desktop::dictionary::preview(&root).unwrap().summary["files"],
            1
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn fixed_documents_open_without_entering_a_path() {
        let root =
            std::env::temp_dir().join(format!("tools-fixed-documents-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = workspace::prepare(&root).unwrap();
        let formation = Document::open_or_new_fixed(&root, Editor::Formation, "").unwrap();
        assert_eq!(formation.file, "out/data/formation/formation.csv");
        assert_eq!(
            tools_core::formation::editor_import_draft(&formation.text)
                .unwrap()
                .len(),
            1
        );
        assert!(formation.dirty());
        assert_eq!(
            Document::open_or_new_fixed(&root, Editor::Gacha, "rare")
                .unwrap()
                .file,
            "assets/gacha/gacha_rare_0.json"
        );
        assert_eq!(
            Document::open_or_new_fixed(&root, Editor::QuestRoutes, "")
                .unwrap()
                .file,
            tools_desktop::other_documents::ROUTES
        );
        let existing = root.join("out/data/quest");
        fs::create_dir_all(&existing).unwrap();
        fs::write(existing.join("quest_routes.json"), "{}").unwrap();
        assert!(
            !Document::open_or_new_fixed(&root, Editor::QuestRoutes, "")
                .unwrap()
                .dirty()
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn native_editor_panels_render_without_mutating_open_documents() {
        let root =
            std::env::temp_dir().join(format!("tools-native-editor-panels-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for editor in Editor::ALL {
            let mut app = App::new();
            app.root = Some(root.clone());
            app.editor = editor;
            app.document = match editor {
                Editor::Scene
                | Editor::Quest
                | Editor::Gacha
                | Editor::QuestRoutes
                | Editor::Motion => Some(
                    Document::new_document(
                        &root,
                        editor,
                        match editor {
                            Editor::Quest => "1",
                            Editor::Gacha => "normal",
                            _ => "sample",
                        },
                    )
                    .unwrap(),
                ),
                Editor::Formation => {
                    let text = format!(
                        "{}\n1,Formation,,1,NONE,,,,,,,,\n",
                        tools_core::formation::HEADERS.join(",")
                    );
                    Some(
                        Document::create(&root, editor, "out/data/formation/formation.csv", text)
                            .unwrap(),
                    )
                }
                Editor::Atlas | Editor::Dictionary => None,
                _ => {
                    let kind = tools_desktop::master::name(editor).unwrap();
                    let file = tools_core::tool_catalog::default_master_path(kind).unwrap();
                    let text = tools_core::csv::encode(
                        tools_desktop::master::columns(editor).unwrap(),
                        &[],
                        false,
                        false,
                        tools_core::csv::MAX_BYTES,
                    )
                    .unwrap();
                    Some(Document::create(&root, editor, &file, text).unwrap())
                }
            };
            app.refresh();
            let previous = app.document.as_ref().map(|document| document.text.clone());
            let context = egui::Context::default();
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 900.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    app.menu(ctx);
                    app.files_panel(ctx);
                    app.document_panel(ctx);
                },
            );
            assert!(
                !output.shapes.is_empty(),
                "{} rendered no widgets",
                editor.label()
            );
            assert_eq!(
                app.document.as_ref().map(|document| document.text.clone()),
                previous,
                "{} changed document without input",
                editor.label()
            );
            assert!(app.status.is_empty(), "{}: {}", editor.label(), app.status);
        }
        fs::remove_dir_all(root).unwrap();
    }
}

mod asset_views;
use asset_views::{animation_view, asset_browser, atlas_view, gpu_canvas};

mod quests;
use quests::{quest_catalog, quest_generator_view, quest_view};

mod publishing;
use publishing::{dictionary_view, publication_view};

mod editors;
use editors::{effects_view, formation_view, json_editor, master_view};
