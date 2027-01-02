use super::*;
impl App {
    pub(super) fn shortcut_windows(&mut self, ctx: &egui::Context) {
        if self.source_open
            || self.effects_open
            || self.publication_open
            || self.generator_open
            || self.quest_catalog_open
            || self.notices.open
            || self.editor == Editor::Scene
                && (self.scene.modal_open() || self.scene_files.modal_open())
        {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.shortcut_help = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.tool_search = true;
            self.tool_query.clear();
            self.focus_tool_search = true;
        }
        if !self.home
            && !self.shortcut_help
            && !self.tool_search
            && self.editor == Editor::ForbiddenWords
            && let Some(root) = &self.root
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
            self.status =
                editors::forbidden_words_view::save_message(self.forbidden_words.save(root));
        }
        if !self.shortcut_help
            && !self.tool_search
            && ctx.input_mut(|i| {
                !i.modifiers.shift && i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
            })
        {
            if self.home {
                self.focus_home_search = true;
            } else if self.document.is_some() && tools_desktop::master::name(self.editor).is_some()
            {
                self.master.focus_search();
            } else if self.document.is_some() && self.editor == Editor::Formation {
                self.formations.focus_search();
            } else if self.document.is_some() && self.editor == Editor::Scene {
                self.scene.focus_search();
            } else if self.document.is_some() && self.editor == Editor::Gacha {
                self.gacha.focus_search();
            } else if self.document.is_some() && self.editor == Editor::QuestRoutes {
                self.routes.focus_search();
            } else if self.editor == Editor::ForbiddenWords {
                self.forbidden_words.focus_search();
            } else if self.editor == Editor::Atlas {
                self.files_visible = true;
                self.atlas.focus_browser_search();
            } else if !matches!(
                self.editor,
                Editor::Dictionary | Editor::Formation | Editor::ForbiddenWords
            ) {
                self.files_visible = true;
                self.focus_file_search = true;
            }
        }
        if !self.home
            && !self.shortcut_help
            && !self.tool_search
            && !matches!(
                self.editor,
                Editor::Dictionary | Editor::Formation | Editor::ForbiddenWords
            )
            && ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::F,
                )
            })
        {
            self.files_visible = true;
            if self.editor == Editor::Atlas {
                self.atlas.focus_browser_search();
            } else {
                self.focus_file_search = true;
            }
        }
        if self.shortcut_help {
            let response = egui::Modal::new(egui::Id::new("shortcut-help")).show(ctx, |ui| {
                ui.heading("キーボード操作");
                for text in [
                    "Ctrl / Cmd + F: 検索欄へ移動",
                    "Ctrl / Cmd + Shift + F: ファイル検索",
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
                ui.set_width((ui.ctx().screen_rect().width() - 48.0).clamp(1.0, 620.0));
                let search = list_ui::search(
                    ui,
                    "tool-finder",
                    &mut self.tool_query,
                    "名前・機能で検索",
                    std::mem::take(&mut self.focus_tool_search),
                    true,
                );
                let candidates = Editor::ALL
                    .into_iter()
                    .filter(|editor| {
                        list_ui::matches_search(
                            &format!(
                                "{} {} {}",
                                editor_title(*editor),
                                editor.label(),
                                editor_description(*editor)
                            ),
                            &self.tool_query,
                        )
                    })
                    .map(|editor| {
                        (
                            editor,
                            format!(
                                "{}  —  {}",
                                editor_title(editor),
                                editor_description(editor)
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                let entries = candidates
                    .iter()
                    .map(|(editor, label)| list_ui::Item {
                        key: editor.label(),
                        label,
                        tooltip: editor_description(*editor),
                    })
                    .collect::<Vec<_>>();
                if entries.is_empty() {
                    ui.weak("検索に一致するツールがありません。");
                }
                self.tool_list
                    .show(
                        ui,
                        &entries,
                        None,
                        &search,
                        list_ui::Options {
                            id: "tool-finder-rows",
                            row_height: 32.0,
                            max_height: Some(
                                (ui.ctx().screen_rect().height() - 160.0).clamp(36.0, 400.0),
                            ),
                            select_on_move: false,
                            reveal: false,
                        },
                    )
                    .and_then(|key| {
                        candidates
                            .into_iter()
                            .find(|(editor, _)| editor.label() == key)
                            .map(|(editor, _)| editor)
                    })
            });
            if let Some(editor) = response.inner {
                self.change_editor(editor);
                self.tool_search = false;
            } else if response.should_close() {
                self.tool_search = false;
            }
        }
    }
}
