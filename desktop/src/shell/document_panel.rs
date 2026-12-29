use super::*;
use crate::widgets::numeric_input;
impl App {
    pub(super) fn document_panel(&mut self, ctx: &egui::Context) {
        let mut refresh = false;
        let mut open_story = None;
        let mut open_quest = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.home {
                self.home_panel(ui);
                return;
            }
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
            if self.editor == Editor::ForbiddenWords
                && let Some(root) = &self.root
            {
                self.forbidden_words.show(ui, root, &mut self.status);
                return;
            }
            if let Some(document) = &mut self.document {
                ui.horizontal(|ui| {
                    ui.heading(document.file.rsplit('/').next().unwrap_or(&document.file))
                        .on_hover_text(&document.file);
                    if document.editor == Editor::Scene
                        && self.scene_files.rename(ui, document, &mut self.status)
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
                let modal_open = self.tool_search
                    || self.shortcut_help
                    || self.notices.open
                    || self.source_open
                    || self.publication_open
                    || self.generator_open
                    || self.quest_catalog_open
                    || self.effects_open
                    || document.editor == Editor::Gacha && self.gacha.modal_open()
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
                let was_dirty = document.dirty();
                let mut history_changed = false;
                ui.horizontal_wrapped(|ui| {
                    save_requested |= ui
                        .add_enabled(
                            document.writable() && (document.dirty() || text_focused),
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
                        history_changed = true;
                    }
                    if ui
                        .add_enabled(document.can_redo(), egui::Button::new("やり直す"))
                        .clicked()
                        || redo && document.can_redo()
                    {
                        document.redo();
                        history_changed = true;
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
                        if document.editor == Editor::Scene {
                            match document.scene_wire_text() {
                                Ok(text) => {
                                    self.scene_source_text = text;
                                    self.source_open = true;
                                }
                                Err(error) => self.status = error,
                            }
                        } else {
                            self.source_open = true;
                        }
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
                if save_requested {
                    numeric_input::begin_save(ctx);
                }
                // Reuse the snapshot only if undo, recovery or a document switch left the exact same text.
                let previous =
                    if document.editor != Editor::Motion && self.before_edit == document.text {
                        std::mem::take(&mut self.before_edit)
                    } else {
                        document.text.clone()
                    };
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
                    open_story = self.quest_story.show(ui, document, &mut self.status);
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
                                open_quest = self.routes.take_open_quest();
                            }
                            if document.editor == Editor::Motion {
                                self.motion.show(ui, document, &mut self.status);
                            }
                        });
                }
                if save_requested && let Some(error) = numeric_input::finish_save(ctx) {
                    self.status = format!("保存できませんでした。{error}");
                } else if save_requested && document.dirty() && document.writable() {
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
                            let text = if document.editor == Editor::Scene {
                                &mut self.scene_source_text
                            } else {
                                &mut document.text
                            };
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .id_salt(&document.file)
                                    .code_editor()
                                    .interactive(editable)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(30),
                            );
                            if document.editor == Editor::Scene
                                && ui
                                    .add_enabled(editable, egui::Button::new("編集内容を適用"))
                                    .clicked()
                            {
                                self.status = document
                                    .replace_scene_wire_text(&self.scene_source_text)
                                    .map(|_| "編集内容を適用しました。".into())
                                    .unwrap_or_else(|error| error);
                            }
                        });
                }
                if (history_changed || previous != document.text) && document.supports_draft() {
                    if document.dirty() {
                        self.draft_due = Some((
                            document.file.clone(),
                            std::time::Instant::now() + std::time::Duration::from_millis(500),
                        ));
                    } else {
                        self.draft_due = None;
                        if was_dirty && let Err(error) = document.clear_reverted_formation() {
                            self.status = error;
                        }
                    }
                }
                let previous = if document.editor == Editor::Scene {
                    self.scene.history_previous(previous)
                } else {
                    Some(previous)
                };
                if let Some(previous) = previous {
                    if document.editor != Editor::Motion && previous == document.text {
                        self.before_edit = previous;
                    } else {
                        document.remember(previous);
                    }
                }
            } else {
                ui.heading("ファイルを選択してください");
                if !self.files_visible && ui.button("ファイル一覧を表示").clicked() {
                    self.files_visible = true;
                }
            }
        });
        if refresh {
            self.refresh();
        }
        if let Some(sid) = open_story {
            self.change_editor(Editor::QuestRoutes);
            if self.editor == Editor::QuestRoutes {
                self.routes.focus_story(sid);
            }
        } else if let Some(action) = open_quest
            && let Some(root) = &self.root
        {
            use crate::quests::quest_routes::QuestAction;
            let result = match action {
                QuestAction::Open(id) => {
                    Document::open(root, Editor::Quest, &format!("out/quest/{id}.json"))
                }
                QuestAction::Create(id) => {
                    Document::new_document(root, Editor::Quest, &id.to_string())
                }
            };
            match result {
                Ok(document) => {
                    self.change_editor(Editor::Quest);
                    if self.editor == Editor::Quest {
                        self.adopt_document(document);
                        self.reveal_file = true;
                    }
                }
                Err(error) => self.status = error,
            }
        }
    }
}
