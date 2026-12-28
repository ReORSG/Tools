use super::*;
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
                let query = list_ui::SearchQuery::new(&self.file_search);
                let files = self
                    .files
                    .iter()
                    .filter(|file| self.editor != Editor::Scene || self.scene_files.includes(file))
                    .filter(|file| {
                        query.matches(file)
                            || self.editor == Editor::Quest
                                && self
                                    .quest_catalog
                                    .label(file)
                                    .is_some_and(|label| query.matches(label))
                    })
                    .map(|file| list_ui::Item {
                        key: file,
                        label: if self.editor == Editor::Gacha {
                            file
                        } else if self.editor == Editor::Quest {
                            self.quest_catalog.label(file).unwrap_or(file)
                        } else {
                            file.rsplit('/').next().unwrap_or(file)
                        },
                        tooltip: file,
                    })
                    .collect::<Vec<_>>();
                ui.label(format!("表示 {} / {}件", files.len(), self.files.len()));
                let selected = self.document.as_ref().map(|doc| doc.file.as_str());
                let chosen = self.file_list.show(
                    ui,
                    &files,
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
}
