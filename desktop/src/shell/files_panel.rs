use super::*;

#[derive(Default)]
pub(super) struct FileMatches {
    pub(super) valid: bool,
    query: String,
    folder: Option<String>,
    indices: Vec<usize>,
    total: usize,
    label_revision: u64,
}

impl App {
    pub(super) fn files_panel(&mut self, ctx: &egui::Context) {
        if self.home
            || !self.files_visible
            || matches!(self.editor, Editor::Dictionary | Editor::ForbiddenWords)
            || self.editor == Editor::Formation && self.document.is_some()
        {
            return;
        }
        egui::SidePanel::left("files")
            .default_width(if self.editor == Editor::Motion {
                210.0
            } else {
                270.0
            })
            .width_range(if self.editor == Editor::Motion {
                160.0..=320.0
            } else {
                180.0..=520.0
            })
            .show(ctx, |ui| {
                ui.heading("ファイル");
                if self.editor == Editor::Atlas {
                    if let Some(root) = &self.root {
                        self.atlas.show_browser(ui, root, &mut self.status);
                    }
                    return;
                }
                if self.editor == Editor::Quest {
                    if ui.button("ランダム生成").clicked() {
                        self.generator_open = true;
                    }
                    if ui.button("クエスト一覧管理").clicked() {
                        self.quest_catalog_open = true;
                    }
                }
                if self.editor == Editor::Scene {
                    if self.scene_files.refresh_due(ctx) {
                        self.refresh();
                    }
                    self.scene_files.select_folder(ui);
                }
                if matches!(self.editor, Editor::Scene | Editor::Quest | Editor::Motion) {
                    if self.editor == Editor::Scene {
                        ui.label("シーン名（小文字英数字・_）").on_hover_text(
                            "先頭は英字、拡張子は不要です。フォルダー/名前も指定できます。",
                        );
                    }
                    if self.editor == Editor::Quest {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_name)
                                .hint_text("クエストID（空欄で自動採番）"),
                        );
                    } else {
                        ui.text_edit_singleline(&mut self.new_name);
                    }
                    if ui
                        .button(if self.editor == Editor::Scene {
                            "新規シーン"
                        } else if self.editor == Editor::Quest {
                            "新規クエスト"
                        } else {
                            "新規プロジェクト"
                        })
                        .clicked()
                        && self.allow_leave()
                        && let Some(root) = &self.root
                    {
                        let name = if self.editor == Editor::Scene {
                            self.scene_files.new_name(self.new_name.trim())
                        } else {
                            self.new_name.clone()
                        };
                        match Document::new_document(root, self.editor, &name) {
                            Ok(document) => self.adopt_new_document(document),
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
                                    self.adopt_document(document);
                                }
                                Err(error) => self.status = error,
                            }
                        }
                    }
                }
                if self.editor == Editor::Gacha {
                    self.limited_gacha_creation(ui);
                }
                if tools_desktop::master::name(self.editor).is_some()
                    && ui.button("標準CSVを開く・新規作成").clicked()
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
                            self.adopt_document(document);
                        }
                        Err(error) => self.status = error,
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("更新").clicked() {
                        self.refresh();
                    }
                });
                let search = list_ui::search(
                    ui,
                    "file-search",
                    &mut self.file_search,
                    "ファイル名・パスを検索",
                    std::mem::take(&mut self.focus_file_search),
                    true,
                );
                let matches = &mut self.file_matches;
                if !matches.valid
                    || matches.query != self.file_search
                    || matches.label_revision != self.quest_catalog.label_revision
                    || matches.folder != self.scene_files.folder
                {
                    let query = list_ui::SearchQuery::new(&self.file_search);
                    matches.indices.clear();
                    matches.total = 0;
                    for (index, file) in self.files.iter().enumerate() {
                        if self.editor == Editor::Scene && !self.scene_files.includes(file) {
                            continue;
                        }
                        matches.total += 1;
                        if query.matches(file)
                            || self.editor == Editor::Quest
                                && self
                                    .quest_catalog
                                    .label(file)
                                    .is_some_and(|label| query.matches(label))
                        {
                            matches.indices.push(index);
                        }
                    }
                    matches.query.clone_from(&self.file_search);
                    matches.folder.clone_from(&self.scene_files.folder);
                    matches.label_revision = self.quest_catalog.label_revision;
                    matches.valid = true;
                }
                ui.label(format!(
                    "表示 {} / {}件",
                    matches.indices.len(),
                    matches.total
                ));
                let selected = self.document.as_ref().map(|doc| doc.file.as_str());
                let chosen = self.file_list.show_indexed(
                    ui,
                    matches.indices.len(),
                    |row| {
                        let file = &self.files[matches.indices[row]];
                        list_ui::Item {
                            key: file,
                            label: if self.editor == Editor::Gacha {
                                file
                            } else if self.editor == Editor::Quest {
                                self.quest_catalog.label(file).unwrap_or(file)
                            } else {
                                file.rsplit('/').next().unwrap_or(file)
                            },
                            tooltip: file,
                        }
                    },
                    selected,
                    &search,
                    list_ui::Options {
                        id: "file-list",
                        row_height: 28.0,
                        max_height: None,
                        select_on_move: false,
                        reveal: std::mem::take(&mut self.reveal_file),
                    },
                );
                if let Some(file) = chosen
                    && selected != Some(file.as_str())
                    && self.allow_leave()
                    && let Some(root) = &self.root
                {
                    match Document::open(root, self.editor, &file) {
                        Ok(document) => {
                            self.adopt_document(document);
                        }
                        Err(error) => self.status = error,
                    }
                }
            });
    }

    pub(super) fn quest_windows(&mut self, ctx: &egui::Context) {
        if self.home || self.editor != Editor::Quest {
            return;
        }
        let clean = !self.dirty();
        let mut refresh = false;
        if self.generator_open
            && let Some(root) = &self.root
        {
            egui::Window::new("クエストのランダム生成")
                .open(&mut self.generator_open)
                .default_width(720.0)
                .vscroll(true)
                .show(ctx, |ui| {
                    refresh = self.generator.show(ui, root, &mut self.status, clean);
                });
        }
        if let Some(document) = self.generator.take_document() {
            self.adopt_document(document);
            self.reveal_file = true;
            self.generator_open = false;
        }
        if self.quest_catalog_open
            && let Some(root) = &self.root
        {
            let mut changed = false;
            egui::Window::new("クエスト一覧管理")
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
    }
}

impl App {
    fn limited_gacha_creation(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("期間限定ガチャを作成", |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("ガチャID（1以上）"));
            ui.horizontal_wrapped(|ui| {
                for (label, kind) in [("騎士ポイント", "normal"), ("聖王石", "rare")] {
                    if ui.button(label).clicked()
                        && self.allow_leave()
                        && let Some(root) = &self.root
                    {
                        let name = format!("{kind}/{}", self.new_name.trim());
                        match Document::new_document(root, Editor::Gacha, &name) {
                            Ok(document) => self.adopt_new_document(document),
                            Err(error) => self.status = error,
                        }
                    }
                }
            });
        });
    }
}
