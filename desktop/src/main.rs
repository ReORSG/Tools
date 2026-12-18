mod animation_view;
mod atlas_view;
mod dictionary_view;
mod effects_view;
mod formation_view;
mod gpu_canvas;
mod json_editor;
mod master_view;
mod other_views;
mod publication_view;
mod quest_catalog;
mod quest_generator_view;
mod quest_view;
mod scene_view;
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
    waves: quest_view::WaveEditor,
    quest_catalog: quest_catalog::QuestCatalog,
    generator: quest_generator_view::Generator,
    formations: formation_view::FormationEditor,
    master: master_view::MasterEditor,
    effects: effects_view::EffectsEditor,
    scene: scene_view::SceneEditor,
    gacha: other_views::GachaEditor,
    routes: other_views::RouteEditor,
    motion: other_views::MotionEditor,
    dictionary: dictionary_view::DictionaryView,
    atlas: atlas_view::AtlasView,
    publication: publication_view::PublicationPanel,
    draft_due: Option<(String, std::time::Instant)>,
    new_name: String,
    shortcut_help: bool,
    tool_search: bool,
    tool_query: String,
    file_focus: Option<egui::Id>,
}

impl App {
    fn new() -> Self {
        Self {
            root: None,
            editor: Editor::Quest,
            files: vec![],
            document: None,
            status: String::new(),
            waves: Default::default(),
            quest_catalog: Default::default(),
            generator: Default::default(),
            formations: Default::default(),
            master: Default::default(),
            effects: Default::default(),
            scene: Default::default(),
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
            file_focus: None,
        }
    }

    fn refresh(&mut self) {
        self.files.clear();
        if let Some(root) = &self.root {
            match self.editor.files(root) {
                Ok(files) => self.files = files,
                Err(error) => self.status = error,
            }
        }
    }

    fn dirty(&self) -> bool {
        self.document.as_ref().is_some_and(Document::dirty) || self.effects.dirty()
    }

    fn allow_leave(&self) -> bool {
        !self.dirty()
            || rfd::MessageDialog::new()
                .set_title("未保存の変更")
                .set_description("未保存の変更を破棄しますか？")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
}

impl App {
    fn shortcut_windows(&mut self, ctx: &egui::Context) {
        if self.scene.modal_open() && self.editor == Editor::Scene {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.shortcut_help = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.tool_search = true;
            self.tool_query.clear();
        }
        if self.shortcut_help {
            let response = egui::Modal::new(egui::Id::new("shortcut-help")).show(ctx, |ui| {
                ui.heading("キーボード操作");
                for text in [
                    "Ctrl / Cmd + K: ツール検索",
                    "Ctrl / Cmd + S: 保存",
                    "Ctrl / Cmd + Z / Y: 元に戻す / やり直す",
                    "Ctrl / Cmd + Shift + Z: やり直す",
                    "Scene: Ctrl / Cmd + A / C / V / D: 選択・コピー・貼り付け・複製",
                    "Scene: Delete / Backspace: 削除",
                    "Scene: F2: 名前変更",
                    "Scene: 矢印キー: 移動 (Shift: 10倍)",
                    "Motion: Space: 再生・停止、左右キー: フレーム移動",
                    "Escape: ダイアログを閉じる",
                ] {
                    ui.label(text);
                }
                ui.button("閉じる").clicked()
            });
            if response.inner || response.should_close() {
                self.shortcut_help = false;
            }
        }
        if self.tool_search {
            let response = egui::Modal::new(egui::Id::new("tool-search")).show(ctx, |ui| {
                ui.heading("ツール検索");
                ui.text_edit_singleline(&mut self.tool_query);
                let query = self.tool_query.to_lowercase();
                Editor::ALL
                    .into_iter()
                    .filter(|editor| editor.label().to_lowercase().contains(&query))
                    .find(|editor| ui.button(editor.label()).clicked())
            });
            if let Some(editor) = response.inner {
                if editor != self.editor && self.allow_leave() {
                    self.editor = editor;
                    self.effects = Default::default();
                    self.draft_due = None;
                    self.document = None;
                    self.scene.stop_audio();
                    self.refresh();
                }
                self.tool_search = false;
            } else if response.should_close() {
                self.tool_search = false;
            }
        }
    }
    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(root) = &self.root {
                    ui.label(root.display().to_string());
                }
            });
            ui.horizontal(|ui| {
                for editor in Editor::ALL {
                    if ui
                        .selectable_label(self.editor == editor, editor.label())
                        .clicked()
                        && editor != self.editor
                        && self.allow_leave()
                    {
                        self.editor = editor;
                        self.effects = Default::default();
                        self.draft_due = None;
                        self.document = None;
                        self.refresh();
                    }
                }
            });
            let clean = !self.dirty();
            self.publication
                .show(ui, self.root.as_deref(), clean, &mut self.status);
        });
    }

    fn files_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("files").show(ctx, |ui| {
            ui.heading("ファイル");
            let clean = !self.dirty();
            if self.editor == Editor::Quest
                && let Some(root) = &self.root
                && self.generator.show(ui, root, &mut self.status, clean)
            {
                self.quest_catalog = Default::default();
                self.refresh();
            }
            if let Some(document) = self.generator.take_document() {
                self.document = Some(document);
                self.draft_due = None;
            }
            if self.editor == Editor::Quest
                && let Some(root) = &self.root
                && self.quest_catalog.show(ui, root, &mut self.status, clean)
            {
                self.document = None;
                self.refresh();
            }
            if matches!(self.editor, Editor::Scene | Editor::Quest | Editor::Motion) {
                ui.text_edit_singleline(&mut self.new_name);
                if ui.button("New document").clicked()
                    && self.allow_leave()
                    && let Some(root) = &self.root
                {
                    match Document::new_document(root, self.editor, &self.new_name) {
                        Ok(document) => {
                            self.document = Some(document);
                            self.status.clear();
                        }
                        Err(error) => self.status = error,
                    }
                }
            }
            if matches!(
                self.editor,
                Editor::Gacha | Editor::QuestRoutes | Editor::Formation
            ) {
                let targets: &[(&str, &str)] = match self.editor {
                    Editor::Gacha => &[("通常ガチャ", "normal"), ("レアガチャ", "rare")],
                    Editor::QuestRoutes => &[("Quest遷移辞書", "")],
                    Editor::Formation => &[("編成CSV", "")],
                    _ => unreachable!(),
                };
                for &(label, name) in targets {
                    if ui.button(format!("{label}を開く")).clicked()
                        && self.allow_leave()
                        && let Some(root) = &self.root
                    {
                        match Document::open_or_new_fixed(root, self.editor, name) {
                            Ok(document) => {
                                self.document = Some(document);
                                self.status.clear();
                                self.draft_due = None;
                            }
                            Err(error) => self.status = error,
                        }
                    }
                }
            }
            if ui
                .add_enabled(
                    tools_desktop::master::name(self.editor).is_some(),
                    egui::Button::new("標準CSVを開く・新規作成"),
                )
                .clicked()
                && self.allow_leave()
                && let (Some(root), Some(kind), Some(columns)) = (
                    &self.root,
                    tools_desktop::master::name(self.editor),
                    tools_desktop::master::columns(self.editor),
                )
            {
                let result = tools_core::tool_catalog::default_master_path(kind).and_then(|file| {
                    if tools_platform::path::resolve(root, &file, false)
                        .map_err(|e| e.to_string())?
                        .exists()
                    {
                        return Document::open(root, self.editor, &file);
                    }
                    tools_core::csv::encode(columns, &[], false, false, tools_core::csv::MAX_BYTES)
                        .and_then(|text| Document::create(root, self.editor, &file, text))
                });
                match result {
                    Ok(document) => {
                        self.document = Some(document);
                        self.status.clear();
                    }
                    Err(error) => self.status = error,
                }
            }
            if ui.button("再読み込み").clicked() {
                self.refresh();
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let current = self
                    .document
                    .as_ref()
                    .and_then(|doc| self.files.iter().position(|file| *file == doc.file));
                let navigation = self
                    .file_focus
                    .filter(|id| ctx.memory(|m| m.has_focus(*id)))
                    .and_then(|_| {
                        let index = current?;
                        let last = self.files.len().checked_sub(1)?;
                        [
                            (egui::Key::ArrowUp, index.saturating_sub(1)),
                            (egui::Key::ArrowDown, (index + 1).min(last)),
                            (egui::Key::Home, 0),
                            (egui::Key::End, last),
                        ]
                        .into_iter()
                        .find_map(|(key, target)| {
                            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                                .then_some(target)
                        })
                    });
                for (index, file) in self.files.iter().enumerate() {
                    let selected = self.document.as_ref().is_some_and(|d| d.file == *file);
                    let response = ui.selectable_label(selected, file);
                    if (response.clicked() || navigation == Some(index))
                        && !selected
                        && self.allow_leave()
                    {
                        response.request_focus();
                        self.file_focus = Some(response.id);
                        if navigation == Some(index) {
                            response.scroll_to_me(None);
                        }
                        if self.editor == Editor::Atlas {
                            if let Err(error) = self.atlas.open(self.root.as_ref().unwrap(), file) {
                                self.status = error;
                            }
                            continue;
                        }
                        match Document::open(self.root.as_ref().unwrap(), self.editor, file) {
                            Ok(document) => {
                                self.document = Some(document);
                                self.effects = Default::default();
                                self.draft_due = None;
                                self.status.clear();
                            }
                            Err(error) => self.status = error,
                        }
                    }
                    if response.clicked() && selected {
                        response.request_focus();
                        self.file_focus = Some(response.id);
                    }
                }
            });
        });
    }

    fn document_panel(&mut self, ctx: &egui::Context) {
        let mut refresh = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.editor == Editor::Atlas
                && let Some(root) = &self.root
            {
                self.atlas.show(ui, root, &mut self.status);
                return;
            }
            if self.editor == Editor::Dictionary
                && let Some(root) = &self.root
            {
                self.dictionary.show(ui, root, &mut self.status);
                return;
            }
            if let Some(document) = &mut self.document {
                ui.heading(&document.file);
                if !document.writable()
                    && ui.button("Copy Master to editable output").clicked()
                    && let Some(kind) = tools_desktop::master::name(document.editor)
                {
                    let result =
                        tools_core::tool_catalog::default_master_path(kind).and_then(|file| {
                            Document::create(
                                document.root(),
                                document.editor,
                                &file,
                                document.text.clone(),
                            )
                        });
                    match result {
                        Ok(next) => {
                            *document = next;
                            self.status.clear();
                        }
                        Err(error) => self.status = error,
                    }
                }
                let modal_open = self.tool_search
                    || self.shortcut_help
                    || document.editor == Editor::Scene && self.scene.modal_open();
                let text_focused = ctx.wants_keyboard_input()
                    && !(document.editor == Editor::Scene && self.scene.workspace_focused(ctx));
                let redo = !modal_open
                    && !text_focused
                    && ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                            || i.consume_key(
                                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                                egui::Key::Z,
                            )
                    });
                let undo = !modal_open
                    && !text_focused
                    && !redo
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
                let save = !modal_open
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(document.can_undo(), egui::Button::new("Undo"))
                        .clicked()
                        || undo && document.can_undo()
                    {
                        document.undo();
                    }
                    if ui
                        .add_enabled(document.can_redo(), egui::Button::new("Redo"))
                        .clicked()
                        || redo && document.can_redo()
                    {
                        document.redo();
                    }
                });
                if document.supports_draft() {
                    ui.horizontal(|ui| {
                        if ui.button("Save recovery draft").clicked() {
                            self.status = document
                                .save_draft()
                                .map(|_| "Draft saved".into())
                                .unwrap_or_else(|e| e);
                        }
                        if ui.button("Restore draft").clicked()
                            && rfd::MessageDialog::new()
                                .set_title("Restore draft")
                                .set_description("Restore the saved draft into the editor?")
                                .set_buttons(rfd::MessageButtons::YesNo)
                                .show()
                                == rfd::MessageDialogResult::Yes
                        {
                            self.status = document
                                .restore_draft()
                                .map(|_| "Draft restored".into())
                                .unwrap_or_else(|e| e);
                        }
                    });
                }
                let previous = document.text.clone();
                if document.editor == Editor::Quest {
                    self.waves.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Formation {
                    self.formations.show(ui, document, &mut self.status);
                }
                if tools_desktop::master::name(document.editor).is_some() {
                    self.master.show(ui, document, &mut self.status);
                    self.effects.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Gacha {
                    self.gacha.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::QuestRoutes {
                    self.routes.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Motion {
                    self.motion.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Scene {
                    self.scene.show(ui, document, &mut self.status);
                }
                if document.dirty() {
                    ui.label("未保存の変更");
                }
                if ui.button("検証").clicked() {
                    self.status = document
                        .validate()
                        .map(|_| "検証に成功しました".into())
                        .unwrap_or_else(|e| e);
                }
                if (ui
                    .add_enabled(
                        document.dirty() && document.writable(),
                        egui::Button::new("保存"),
                    )
                    .clicked()
                    || save)
                    && document.dirty()
                    && document.writable()
                    && rfd::MessageDialog::new()
                        .set_title("ファイルの保存")
                        .set_description(
                            "選択中のファイルを上書きしますか？ バックアップが保存されます。",
                        )
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                {
                    match tools_desktop::backup_stamp().and_then(|stamp| document.save(&stamp)) {
                        Ok(()) => {
                            self.status = "保存しました".into();
                            refresh = true;
                        }
                        Err(error) => self.status = error,
                    }
                }
                if matches!(
                    document.editor,
                    Editor::Quest | Editor::Motion | Editor::Gacha | Editor::QuestRoutes
                ) {
                    ui.collapsing("Structured document", |ui| {
                        if let Ok(mut value) = tools_core::json::parse(
                            document.text.as_bytes(),
                            tools_platform::write::MAX_WRITE,
                        ) && json_editor::show(ui, &mut value, ui.id().with(&document.file))
                        {
                            match serde_json::to_string_pretty(&value) {
                                Ok(text) => document.text = text,
                                Err(error) => self.status = error.to_string(),
                            }
                        }
                    });
                }
                let editable = document.writable();
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut document.text)
                            .id_salt(&document.file)
                            .code_editor()
                            .interactive(editable)
                            .desired_width(f32::INFINITY)
                            .desired_rows(30),
                    );
                });
                if previous != document.text && document.dirty() && document.supports_draft() {
                    self.draft_due = Some((
                        document.file.clone(),
                        std::time::Instant::now() + std::time::Duration::from_millis(500),
                    ));
                }
                if document.editor == Editor::Scene {
                    if let Some(previous) = self.scene.history_previous(previous) {
                        document.remember(previous);
                    }
                } else {
                    document.remember(previous);
                }
            } else {
                ui.heading("作業フォルダーとファイルを選択してください");
            }
        });
        if refresh {
            self.refresh();
            self.quest_catalog = Default::default();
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
        if self.editor != Editor::Scene || self.document.is_none() {
            self.scene.stop_audio();
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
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
            viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            configure_fonts(&creation.egui_ctx);
            let mut app = App::new();
            let source_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("Tools source root");
            match std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|exe| workspace::prepare(&workspace::application_root(&exe, source_root)))
            {
                Ok(root) => {
                    app.root = Some(root);
                    app.refresh();
                }
                Err(error) => app.status = error,
            }
            Ok(Box::new(app))
        }),
    )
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
