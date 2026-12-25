use eframe::egui;
use std::path::Path;
use tools_core::forbidden_words::Scope;
use tools_desktop::forbidden_words;

#[derive(Default)]
pub(crate) struct View {
    editor: Option<Result<forbidden_words::Editor, String>>,
    name: String,
    result: Option<String>,
}

impl View {
    pub(crate) fn dirty(&self) -> bool {
        matches!(&self.editor, Some(Ok(editor)) if editor.dirty())
    }

    pub(crate) fn save(&mut self, root: &Path) -> Result<bool, String> {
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
        ui.horizontal(|ui| {
            if ui.button("ルールを追加").clicked() {
                match editor.add() {
                    Ok(_) => self.result = None,
                    Err(error) => *status = error,
                }
            }
            if ui.button("保存").clicked() {
                *status = save_message(editor.save(root));
            }
        });
        ui.horizontal(|ui| {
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
                self.result = Some(match editor.compile() {
                    Ok(rules) => match rules.matching_rule(scope, &self.name) {
                        Some(id) => format!("禁止語に一致しました。ルールID {id}"),
                        None => "禁止語に一致しませんでした。".into(),
                    },
                    Err(error) => error,
                });
            }
        });
        if let Some(result) = &self.result {
            ui.label(result);
        }
        ui.separator();
        let mut delete = None;
        let row_height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().show_rows(
            ui,
            row_height,
            editor.source.rules.len(),
            |ui, rows| {
                for index in rows {
                    let rule = &mut editor.source.rules[index];
                    ui.push_id(rule.id, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(rule.id.to_string());
                            if ui.text_edit_singleline(&mut rule.word).changed() {
                                self.result = None;
                            }
                            for (scope, label) in [
                                (Scope::PlayerName, "プレイヤー名"),
                                (Scope::Chat, "チャット"),
                            ] {
                                let mut selected = rule.scopes.contains(&scope);
                                if ui.checkbox(&mut selected, label).changed() {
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
            },
        );
        if let Some(index) = delete {
            editor.source.rules.remove(index);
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
