mod animation_view;
mod asset_browser;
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
mod scene_files;
mod scene_view;
mod workspace;
use eframe::egui;
use std::path::PathBuf;
use tools_desktop::{Document, Editor};

fn editor_title(editor: Editor) -> &'static str {
    match editor {
        Editor::Scene => "シーン編集",
        Editor::Quest => "クエスト編集",
        Editor::Formation => "編成編集",
        Editor::Character => "キャラクターマスター",
        Editor::Skill => "Skillマスター",
        Editor::Ability => "Abilityマスター",
        Editor::Tactics => "Tacticsマスター",
        Editor::OfflineItem => "Offline Itemマスター",
        Editor::Gacha => "ガチャ排出編集",
        Editor::QuestRoutes => "Quest遷移辞書",
        Editor::Motion => "モーション編集",
        Editor::Dictionary => "アセット辞書",
        Editor::Atlas => "素材ビューアー",
    }
}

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
    scene_files: scene_files::SceneFiles,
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
    file_search: String,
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
            file_focus: None,
            file_search: String::new(),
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
        }
    }

    fn dirty(&self) -> bool {
        self.document.as_ref().is_some_and(Document::dirty) || self.effects.dirty()
    }

    fn allow_leave(&self) -> bool {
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
        !self.dirty()
            || rfd::MessageDialog::new()
                .set_title("未保存の変更")
                .set_description("未保存の変更を破棄しますか？")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }

    fn change_editor(&mut self, editor: Editor) {
        if editor == self.editor || !self.allow_leave() {
            return;
        }
        self.editor = editor;
        self.effects = Default::default();
        self.draft_due = None;
        self.document = None;
        self.scene.stop_audio();
        self.file_search.clear();
        self.file_focus = None;
        self.source_open = false;
        self.effects_open = false;
        self.generator_open = false;
        self.quest_catalog_open = false;
        self.refresh();
        if editor == Editor::Formation {
            self.formations = Default::default();
            if let Some(root) = &self.root {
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
            }
        }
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
                    .filter(|editor| {
                        editor.label().to_lowercase().contains(&query)
                            || editor_title(*editor).to_lowercase().contains(&query)
                    })
                    .find(|editor| ui.button(editor_title(*editor)).clicked())
            });
            if let Some(editor) = response.inner {
                self.change_editor(editor);
                self.tool_search = false;
            } else if response.should_close() {
                self.tool_search = false;
            }
        }
    }
    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu")
            .exact_height(38.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("制作ツール");
                    ui.separator();
                    ui.label(editor_title(self.editor));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("公開データ出力").clicked() {
                            self.publication_open = true;
                        }
                        if ui.button("操作ヘルプ").clicked() {
                            self.shortcut_help = true;
                        }
                        if ui.button("ツール検索").clicked() {
                            self.tool_search = true;
                            self.tool_query.clear();
                        }
                    });
                });
            });
        egui::SidePanel::left("tool-navigation")
            .exact_width(156.0)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (label, editors) in [
                        ("制作", &[Editor::Scene, Editor::Motion, Editor::Atlas][..]),
                        (
                            "ゲーム設計",
                            &[
                                Editor::Quest,
                                Editor::QuestRoutes,
                                Editor::Formation,
                                Editor::Gacha,
                            ][..],
                        ),
                        (
                            "マスターデータ",
                            &[
                                Editor::Character,
                                Editor::Skill,
                                Editor::Ability,
                                Editor::Tactics,
                                Editor::OfflineItem,
                            ][..],
                        ),
                        ("素材管理", &[Editor::Dictionary][..]),
                    ] {
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new(label).weak().small());
                        for &editor in editors {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 30.0],
                                    egui::Button::new(editor_title(editor))
                                        .selected(self.editor == editor),
                                )
                                .clicked()
                            {
                                self.change_editor(editor);
                            }
                        }
                    }
                });
            });
        if self.publication_open {
            let clean = !self.dirty();
            egui::Window::new("公開データ出力")
                .open(&mut self.publication_open)
                .collapsible(false)
                .show(ctx, |ui| {
                    self.publication
                        .show(ui, self.root.as_deref(), clean, &mut self.status)
                });
        }
    }

    fn files_panel(&mut self, ctx: &egui::Context) {
        if self.editor == Editor::Dictionary
            || self.editor == Editor::Formation && self.document.is_some()
        {
            return;
        }
        egui::SidePanel::left("files")
            .default_width(210.0)
            .width_range(160.0..=320.0)
            .show(ctx, |ui| {
                ui.heading("ファイル");
                if self.editor == Editor::Atlas {
                    if let Some(root) = &self.root {
                        self.atlas.show_browser(ui, root, &mut self.status);
                    }
                    return;
                }
                let clean = !self.dirty();
                if self.editor == Editor::Quest {
                    if ui.button("ランダム生成").clicked() {
                        self.generator_open = true;
                    }
                    if ui.button("Quest一覧管理").clicked() {
                        self.quest_catalog_open = true;
                    }
                }
                let mut refresh = false;
                if self.generator_open
                    && let Some(root) = &self.root
                {
                    egui::Window::new("Questランダム生成")
                        .open(&mut self.generator_open)
                        .default_width(720.0)
                        .vscroll(true)
                        .show(ctx, |ui| {
                            refresh = self.generator.show(ui, root, &mut self.status, clean);
                        });
                }
                if let Some(document) = self.generator.take_document() {
                    self.document = Some(document);
                    self.draft_due = None;
                    self.generator_open = false;
                }
                if self.quest_catalog_open
                    && let Some(root) = &self.root
                {
                    let mut changed = false;
                    egui::Window::new("Quest一覧管理")
                        .open(&mut self.quest_catalog_open)
                        .default_width(620.0)
                        .vscroll(true)
                        .show(ctx, |ui| {
                            changed = self.quest_catalog.show(ui, root, &mut self.status, clean);
                        });
                    if changed {
                        self.document = None;
                        refresh = true;
                    }
                }
                if refresh {
                    self.refresh();
                }
                if self.editor == Editor::Scene {
                    self.scene_files.select_folder(ui, &self.files);
                }
                if matches!(self.editor, Editor::Scene | Editor::Quest | Editor::Motion) {
                    if self.editor == Editor::Scene {
                        ui.label("シーン名（フォルダー/名前も指定可能）");
                    }
                    ui.text_edit_singleline(&mut self.new_name);
                    if ui
                        .button(if self.editor == Editor::Scene {
                            "新規シーン"
                        } else {
                            "New document"
                        })
                        .clicked()
                        && self.allow_leave()
                        && let Some(root) = &self.root
                    {
                        let name = if self.editor == Editor::Scene {
                            self.scene_files.new_name(&self.new_name)
                        } else {
                            self.new_name.clone()
                        };
                        match Document::new_document(root, self.editor, &name) {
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
                    let result =
                        tools_core::tool_catalog::default_master_path(kind).and_then(|file| {
                            if tools_platform::path::resolve(root, &file, false)
                                .map_err(|e| e.to_string())?
                                .exists()
                            {
                                return Document::open(root, self.editor, &file);
                            }
                            tools_core::csv::encode(
                                columns,
                                &[],
                                false,
                                false,
                                tools_core::csv::MAX_BYTES,
                            )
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
                ui.horizontal(|ui| {
                    if ui.button("更新").clicked() {
                        self.refresh();
                    }
                    ui.label(format!("{}件", self.files.len()));
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.file_search)
                        .hint_text("ファイル名を検索")
                        .desired_width(f32::INFINITY),
                );
                let search = self.file_search.to_lowercase();
                let files = self
                    .files
                    .iter()
                    .filter(|file| self.editor != Editor::Scene || self.scene_files.includes(file))
                    .filter(|file| file.to_lowercase().contains(&search))
                    .cloned()
                    .collect::<Vec<_>>();
                let current = self
                    .document
                    .as_ref()
                    .map(|doc| &doc.file)
                    .and_then(|selected| files.iter().position(|file| file == selected));
                let navigation = self
                    .file_focus
                    .filter(|id| ctx.memory(|m| m.has_focus(*id)))
                    .and_then(|_| {
                        let index = current?;
                        let last = files.len().checked_sub(1)?;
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
                let mut list = egui::ScrollArea::vertical().id_salt("file-list");
                if let Some(index) = navigation {
                    list = list.vertical_scroll_offset(
                        index as f32 * (28.0 + ui.spacing().item_spacing.y),
                    );
                }
                list.show_rows(ui, 28.0, files.len(), |ui, range| {
                    for index in range {
                        let file = &files[index];
                        let selected = self.document.as_ref().is_some_and(|d| d.file == *file);
                        let name = if self.editor == Editor::Gacha {
                            file.as_str()
                        } else {
                            file.rsplit('/').next().unwrap_or(file)
                        };
                        let response = ui
                            .add_sized(
                                [ui.available_width(), 28.0],
                                egui::Button::new(name)
                                    .selected(selected)
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .on_hover_text(file);
                        if (response.clicked() || navigation == Some(index))
                            && !selected
                            && self.allow_leave()
                        {
                            response.request_focus();
                            self.file_focus = Some(response.id);
                            if navigation == Some(index) {
                                response.scroll_to_me(None);
                            }
                            match Document::open(self.root.as_ref().unwrap(), self.editor, file) {
                                Ok(document) => {
                                    self.document = Some(document);
                                    self.effects = Default::default();
                                    self.source_open = false;
                                    self.effects_open = false;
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
                ui.horizontal(|ui| {
                    ui.heading(document.file.rsplit('/').next().unwrap_or(&document.file))
                        .on_hover_text(&document.file);
                    if document.editor == Editor::Scene
                        && self
                            .scene_files
                            .rename(ui, document, &self.files, &mut self.status)
                    {
                        refresh = true;
                        self.draft_due = None;
                    }
                    if document.dirty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 187, 102), "未保存");
                    }
                    if !document.writable() {
                        ui.label("読み取り専用");
                    }
                });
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
                    || self.source_open
                    || self.publication_open
                    || document.editor == Editor::Scene
                        && (self.scene.modal_open() || self.scene_files.modal_open());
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
                let mut save_requested = save;
                ui.horizontal_wrapped(|ui| {
                    save_requested |= ui
                        .add_enabled(
                            document.writable() && document.dirty(),
                            egui::Button::new("保存").fill(egui::Color32::from_rgb(40, 95, 148)),
                        )
                        .clicked();
                    if ui.button("検証").clicked() {
                        self.status = document
                            .validate()
                            .map(|_| "検証に成功しました".into())
                            .unwrap_or_else(|error| error);
                    }
                    if ui
                        .add_enabled(document.can_undo(), egui::Button::new("元に戻す"))
                        .clicked()
                        || undo && document.can_undo()
                    {
                        document.undo();
                    }
                    if ui
                        .add_enabled(document.can_redo(), egui::Button::new("やり直す"))
                        .clicked()
                        || redo && document.can_redo()
                    {
                        document.redo();
                    }
                    if document.supports_draft() {
                        ui.menu_button("復旧", |ui| {
                            if ui.button("復旧用データを保存").clicked() {
                                self.status = document
                                    .save_draft()
                                    .map(|_| "復旧用データを保存しました".into())
                                    .unwrap_or_else(|error| error);
                                ui.close_menu();
                            }
                            if ui.button("復旧用データを読み込む").clicked()
                                && rfd::MessageDialog::new()
                                    .set_title("復旧")
                                    .set_description("保存した復旧用データを読み込みますか？")
                                    .set_buttons(rfd::MessageButtons::YesNo)
                                    .show()
                                    == rfd::MessageDialogResult::Yes
                            {
                                self.status = document
                                    .restore_draft()
                                    .map(|_| "復旧しました".into())
                                    .unwrap_or_else(|error| error);
                                ui.close_menu();
                            }
                        });
                    }
                    if ui.button("ソース表示・編集").clicked() {
                        self.source_open = true;
                    }
                    if matches!(
                        document.editor,
                        Editor::Skill | Editor::Ability | Editor::Tactics
                    ) && ui.button("効果辞書").clicked()
                    {
                        self.effects_open = true;
                    }
                });
                ui.separator();
                let previous = document.text.clone();
                if document.editor == Editor::Scene {
                    self.scene.show(ui, document, &mut self.status);
                } else if tools_desktop::master::name(document.editor).is_some() {
                    self.master.show(ui, document, &mut self.status);
                    if self.effects_open {
                        let mut open = self.effects_open;
                        egui::Window::new("効果辞書")
                            .open(&mut open)
                            .default_width(650.0)
                            .vscroll(true)
                            .show(ctx, |ui| self.effects.show(ui, document, &mut self.status));
                        if !open {
                            self.master.refresh_metadata(document, &mut self.status);
                        }
                        self.effects_open = open;
                    }
                } else if document.editor == Editor::Quest {
                    self.waves.show(ui, document, &mut self.status);
                } else if document.editor == Editor::Formation {
                    self.formations.show(ui, document, &mut self.status);
                } else if document.editor == Editor::Gacha {
                    self.gacha.show(ui, document, &mut self.status);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("document-workspace")
                        .show(ui, |ui| {
                            if document.editor == Editor::QuestRoutes {
                                self.routes.show(ui, document, &mut self.status);
                            }
                            if document.editor == Editor::Motion {
                                self.motion.show(ui, document, &mut self.status);
                            }
                        });
                }
                if save_requested && document.dirty() && document.writable() {
                    match tools_desktop::backup_stamp().and_then(|stamp| document.save(&stamp)) {
                        Ok(()) => {
                            self.status = "保存しました".into();
                            refresh = true;
                        }
                        Err(error) => self.status = error,
                    }
                }
                if self.source_open {
                    egui::Window::new("ソース表示・編集")
                        .open(&mut self.source_open)
                        .default_width(720.0)
                        .default_height(500.0)
                        .vscroll(true)
                        .show(ctx, |ui| {
                            if matches!(
                                document.editor,
                                Editor::Quest
                                    | Editor::Motion
                                    | Editor::Gacha
                                    | Editor::QuestRoutes
                            ) {
                                ui.collapsing("構造化データ編集", |ui| {
                                    if let Ok(mut value) = tools_core::json::parse(
                                        document.text.as_bytes(),
                                        tools_platform::write::MAX_WRITE,
                                    ) && json_editor::show(
                                        ui,
                                        &mut value,
                                        ui.id().with(&document.file),
                                    ) {
                                        match serde_json::to_string_pretty(&value) {
                                            Ok(text) => document.text = text,
                                            Err(error) => self.status = error.to_string(),
                                        }
                                    }
                                });
                            }
                            let editable = document.writable();
                            ui.add(
                                egui::TextEdit::multiline(&mut document.text)
                                    .id_salt(&document.file)
                                    .code_editor()
                                    .interactive(editable)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(30),
                            );
                        });
                }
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
                    }
                    app.root = Some(root);
                    app.refresh();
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
