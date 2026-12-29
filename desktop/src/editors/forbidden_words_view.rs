use eframe::egui;
use std::path::Path;
use tools_core::forbidden_words::Scope;
use tools_desktop::forbidden_words;

#[derive(Default)]
pub(crate) struct View {
    editor: Option<Result<forbidden_words::Editor, String>>,
    name: String,
    search: String,
    focus_search: bool,
    result: Option<String>,
    matched: Option<u32>,
    scope: Option<Scope>,
    visible: Vec<usize>,
    filter_valid: bool,
    previous_focus: Option<egui::Id>,
    dirty_hint: Option<bool>,
    deleted: Option<(usize, tools_core::forbidden_words::Rule<u32>)>,
}

impl View {
    pub(crate) fn focus_search(&mut self) {
        self.focus_search = true;
    }
    pub(crate) fn dirty(&self) -> bool {
        matches!(&self.editor, Some(Ok(editor)) if editor.dirty())
    }

    pub(crate) fn save(&mut self, root: &Path) -> Result<bool, String> {
        self.filter_valid = false;
        self.dirty_hint = None;
        match &mut self.editor {
            Some(Ok(editor)) => editor.save(root),
            _ => Err("禁止語辞書を開いてください。".into()),
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        let editor = self
            .editor
            .get_or_insert_with(|| forbidden_words::Editor::open(root));
        let editor = match editor {
            Ok(editor) => editor,
            Err(error) => {
                ui.label(format!("禁止語辞書を開けませんでした。{error}"));
                if ui.button("再読み込み").clicked() {
                    self.editor = None;
                }
                return;
            }
        };
        ui.label(format!(
            "辞書版 {} ／ {}件",
            editor.source.dictionary_version,
            editor.source.rules.len()
        ));
        let mut jump = None;
        let mut focus_new = false;
        ui.horizontal_wrapped(|ui| {
            let dirty = *self.dirty_hint.get_or_insert_with(|| editor.dirty());
            if dirty {
                ui.colored_label(ui.visuals().warn_fg_color, "未保存");
            }
            if ui.button("ルールを追加").clicked() {
                match editor.add() {
                    Ok(id) => {
                        self.result = None;
                        self.search.clear();
                        self.scope = None;
                        self.dirty_hint = None;
                        jump = Some(id);
                        focus_new = true;
                    }
                    Err(error) => *status = error,
                }
            }
            if let Some((_, rule)) = &self.deleted
                && ui.button(format!("ID {} の削除を戻す", rule.id)).clicked()
                && let Some((index, rule)) = self.deleted.take()
            {
                self.dirty_hint = None;
                jump = Some(rule.id);
                editor.source.rules.insert(index, rule);
                self.result = None;
                self.search.clear();
                self.scope = None;
            }
            if ui
                .add_enabled(dirty || jump.is_some(), egui::Button::new("保存"))
                .clicked()
            {
                self.filter_valid = false;
                self.dirty_hint = None;
                *status = save_message(editor.save(root));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("判定する文字列");
            if ui.text_edit_singleline(&mut self.name).changed() {
                self.result = None;
            }
            let player_name = ui.button("プレイヤー名で確認").clicked();
            let chat = ui.button("チャットで確認").clicked();
            if player_name || chat {
                let scope = if player_name {
                    Scope::PlayerName
                } else {
                    Scope::Chat
                };
                self.matched = None;
                self.result = Some(match editor.compile() {
                    Ok(rules) => match rules.matching_rule(scope, &self.name) {
                        Some(id) => {
                            self.matched = Some(*id);
                            format!("禁止語に一致しました。ルールID {id}")
                        }
                        None => "禁止語に一致しませんでした。".into(),
                    },
                    Err(error) => error,
                });
            }
        });
        if let Some(result) = &self.result {
            ui.horizontal_wrapped(|ui| {
                ui.label(result);
                if self.matched.is_some() && ui.button("該当ルールへ移動").clicked() {
                    self.scope = None;
                    self.search.clear();
                    jump = self.matched;
                }
            });
        }
        ui.separator();
        let previous_scope = self.scope;
        ui.horizontal_wrapped(|ui| {
            ui.label("適用先");
            ui.selectable_value(&mut self.scope, None, "すべて");
            ui.selectable_value(&mut self.scope, Some(Scope::PlayerName), "プレイヤー名");
            ui.selectable_value(&mut self.scope, Some(Scope::Chat), "チャット");
        });
        let search = crate::list_ui::search(
            ui,
            "forbidden-word-search",
            &mut self.search,
            "ルールID・禁止語を検索",
            std::mem::take(&mut self.focus_search),
            false,
        );
        let focused = ui.memory(|memory| memory.focused());
        let word_id = |id: u32| egui::Id::new(("forbidden-word-input", id));
        if !self.filter_valid
            || search.changed
            || previous_scope != self.scope
            || jump.is_some()
            || (!self.search.is_empty() && self.previous_focus != focused)
        {
            let query = crate::list_ui::SearchQuery::new(&self.search);
            self.visible.clear();
            for (index, rule) in editor.source.rules.iter().enumerate() {
                // Keep an active edit visible even after the word stops matching the search.
                if focused == Some(word_id(rule.id))
                    || self.scope.is_none_or(|scope| rule.scopes.contains(&scope))
                        && (query.is_empty()
                            || query.matches(&format!("{} {}", rule.id, rule.word)))
                {
                    self.visible.push(index);
                }
            }
            self.filter_valid = true;
        }
        self.previous_focus = focused;
        let visible = &self.visible;
        ui.weak(format!(
            "表示 {} / {}件",
            visible.len(),
            editor.source.rules.len()
        ));
        if visible.is_empty() {
            ui.weak(if editor.source.rules.is_empty() {
                "ルールを追加してください。"
            } else {
                "検索に一致するルールがありません。"
            });
        }
        let mut delete = None;
        let row_height = ui.spacing().interact_size.y;
        let mut list = egui::ScrollArea::vertical().id_salt("forbidden-word-rows");
        if let Some(id) = jump
            && let Some(position) = visible
                .iter()
                .position(|&i| editor.source.rules[i].id == id)
        {
            // Row offset = preceding rows × (height + gap).
            list = list.vertical_scroll_offset(
                position as f32 * (row_height + ui.spacing().item_spacing.y),
            );
        } else if search.changed || previous_scope != self.scope {
            list = list.vertical_scroll_offset(0.0);
        }
        list.show_rows(ui, row_height, visible.len(), |ui, rows| {
            for &index in &visible[rows] {
                let rule = &mut editor.source.rules[index];
                ui.push_id(rule.id, |ui| {
                    ui.horizontal(|ui| {
                        if self.matched == Some(rule.id) && self.result.is_some() {
                            ui.colored_label(ui.visuals().warn_fg_color, format!("ID {}", rule.id));
                        } else {
                            ui.label(format!("ID {}", rule.id));
                        }
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut rule.word)
                                .id(word_id(rule.id))
                                .hint_text("禁止語を入力")
                                .desired_width((ui.available_width() - 265.0).clamp(60.0, 460.0)),
                        );
                        if focus_new && jump == Some(rule.id) {
                            input.request_focus();
                        }
                        if input.changed() {
                            self.dirty_hint = None;
                            if !self.search.is_empty() && !input.has_focus() {
                                self.filter_valid = false;
                            }
                            self.result = None;
                        }
                        for (scope, label) in [
                            (Scope::PlayerName, "プレイヤー名"),
                            (Scope::Chat, "チャット"),
                        ] {
                            let mut selected = rule.scopes.contains(&scope);
                            if ui.checkbox(&mut selected, label).changed() {
                                self.dirty_hint = None;
                                self.filter_valid = false;
                                if selected {
                                    rule.scopes.push(scope);
                                    rule.scopes.sort_unstable();
                                } else {
                                    rule.scopes.retain(|target| *target != scope);
                                }
                                self.result = None;
                            }
                        }
                        if ui.button("削除").clicked() {
                            delete = Some(index);
                        }
                    });
                });
            }
        });
        if let Some(index) = delete {
            self.dirty_hint = None;
            self.filter_valid = false;
            self.deleted = Some((index, editor.source.rules.remove(index)));
            self.result = None;
        }
    }
}

pub(crate) fn save_message(result: Result<bool, String>) -> String {
    match result {
        Ok(true) => "禁止語辞書を保存しました。".into(),
        Ok(false) => "辞書に変更はありません。".into(),
        Err(error) => error,
    }
}
