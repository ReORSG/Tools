use eframe::egui;
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

pub(super) fn invalid_row(ui: &mut egui::Ui, label: String, drop_row: bool) -> bool {
    ui.label(label);
    ui.colored_label(ui.visuals().error_fg_color, "行の形式が不正です");
    if drop_row {
        ui.label("");
    }
    let remove = ui.button("削除").clicked();
    ui.end_row();
    remove
}

#[derive(Default)]
pub(crate) struct ItemPicker {
    loaded: bool,
    entries: BTreeMap<String, String>,
    error: String,
    open: bool,
    query: String,
}

impl ItemPicker {
    pub fn load(&mut self, root: &Path) {
        self.loaded = true;
        self.entries.clear();
        let file = tools_core::tool_catalog::OFFLINE_ITEM_PATH;
        let result = tools_platform::read::read_at(root, file, tools_core::masters::MAX_BYTES)
            .map_err(|e| e.to_string())
            .and_then(|raw| tools_core::tool_catalog::item_master(Some(&raw), Some(file)))
            .and_then(|value| {
                serde_json::from_value(value["items"].clone()).map_err(|e| e.to_string())
            });
        match result {
            Ok(entries) => {
                self.entries = entries;
                self.error.clear();
            }
            Err(error) => self.error = format!("{file}: {error}"),
        }
    }
    pub fn ensure_loaded(&mut self, root: &Path) {
        if !self.loaded {
            self.load(root);
        }
    }
    pub fn name(&self, id: &str) -> &str {
        self.entries
            .get(id)
            .map(String::as_str)
            .unwrap_or("マスター未登録")
    }
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
    }
    pub fn show(&mut self, ui: &egui::Ui, root: &Path) -> Option<String> {
        if !self.open {
            return None;
        }
        self.ensure_loaded(root);
        let response = egui::Modal::new(egui::Id::new("quest-item-picker")).show(ui.ctx(), |ui| {
            ui.heading("アイテムを選択");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("ID・名前")
                        .desired_width(280.0),
                );
                if ui.button("再取得").clicked() {
                    self.load(root);
                }
            });
            if !self.error.is_empty() {
                ui.label(&self.error);
            }
            let query = self.query.to_lowercase();
            let entries = self
                .entries
                .iter()
                .filter(|(id, name)| id.contains(&query) || name.to_lowercase().contains(&query))
                .collect::<Vec<_>>();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show_rows(ui, 28.0, entries.len(), |ui, range| {
                    let mut selected = None;
                    for (id, name) in &entries[range] {
                        if ui
                            .add_sized(
                                [380.0, 28.0],
                                egui::Button::new(format!("{id}  {name}"))
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .clicked()
                        {
                            selected = Some((*id).clone());
                        }
                    }
                    selected
                })
                .inner
        });
        if response.inner.is_some() || response.should_close() {
            self.open = false;
        }
        response.inner
    }
}

#[derive(Default)]
pub(crate) struct FieldDraft {
    source: Value,
    text: String,
    error: String,
}

impl FieldDraft {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut Value,
        format: impl Fn(&Value) -> String,
        parse: impl Fn(&str) -> Result<Value, String>,
    ) -> bool {
        self.show_step(
            ui,
            value,
            format,
            parse,
            crate::widgets::numeric_input::Step::Unsigned,
        )
    }

    pub fn show_step(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut Value,
        format: impl Fn(&Value) -> String,
        parse: impl Fn(&str) -> Result<Value, String>,
        step: crate::widgets::numeric_input::Step,
    ) -> bool {
        if self.source != *value {
            self.source = value.clone();
            self.text = format(value);
            self.error.clear();
        }
        let edit = crate::widgets::numeric_input::edit_text(ui, &mut self.text, step, |field| {
            field.desired_width(105.0)
        });
        let mut changed = false;
        if edit.cancel {
            self.text = format(value);
            self.error.clear();
        } else if edit.commit {
            match parse(&self.text) {
                Ok(next) => {
                    changed = *value != next;
                    *value = next.clone();
                    self.source = next;
                    self.error.clear();
                }
                Err(error) => {
                    if edit.stepped {
                        self.text = format(value);
                    }
                    self.error = error;
                }
            }
        }
        if !self.error.is_empty() {
            crate::widgets::numeric_input::reject_save(ui, &self.error);
            edit.response.on_hover_text(&self.error);
            ui.colored_label(egui::Color32::LIGHT_RED, "入力値を確認");
        }
        changed
    }
}

pub(crate) fn count(raw: &str) -> Result<Value, String> {
    tools_core::dispatch::invoke(
        &serde_json::json!({"operation":"quest.editor_reward_count","input":{"text":raw}}),
    )
}

pub(crate) fn text(value: &Value) -> String {
    if value.is_null() {
        String::new()
    } else {
        value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reward_count_uses_the_shared_exact_integer_validation() {
        assert_eq!(
            count("9007199254740991").unwrap().as_u64(),
            Some(9007199254740991)
        );
        assert!(count("0").is_err());
        assert!(count("9007199254740992").is_err());
    }
}
