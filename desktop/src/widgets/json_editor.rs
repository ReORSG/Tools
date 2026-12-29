use eframe::egui;
use serde_json::Value;

/// Interactive tree editor. JSON tokens use the project's exact-number parser.
pub fn show(ui: &mut egui::Ui, value: &mut Value, id: egui::Id) -> bool {
    match value {
        Value::Object(fields) => {
            let mut changed = false;
            let mut removed = None;
            for (name, child) in fields.iter_mut() {
                ui.push_id(name, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("削除").clicked() {
                            removed = Some(name.clone());
                        }
                        ui.label(name);
                    });
                    changed |= node(ui, child, id.with(name));
                });
            }
            if let Some(name) = removed {
                fields.shift_remove(&name);
                changed = true;
            }
            if let Some((key, value)) = add_field(ui, id, true)
                && !fields.contains_key(&key)
            {
                fields.insert(key, value);
                changed = true;
            }
            changed
        }
        Value::Array(values) => {
            let mut changed = false;
            let mut removed = None;
            for (index, child) in values.iter_mut().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("削除").clicked() {
                            removed = Some(index);
                        }
                        ui.label(index.to_string());
                    });
                    changed |= node(ui, child, id.with(index));
                });
            }
            if let Some(index) = removed {
                values.remove(index);
                changed = true;
            }
            if let Some((_, value)) = add_field(ui, id, false) {
                values.push(value);
                changed = true;
            }
            changed
        }
        Value::String(text) => ui.text_edit_multiline(text).changed(),
        Value::Bool(flag) => ui.checkbox(flag, "").changed(),
        Value::Number(_) | Value::Null => {
            let mut text = value.to_string();
            if crate::widgets::numeric_input::deferred_text(
                ui,
                &mut text,
                crate::widgets::numeric_input::Step::Unit,
                |field| field,
            )
            .changed()
                && let Ok(parsed) =
                    tools_core::json::parse(text.as_bytes(), tools_core::csv::MAX_BYTES)
            {
                *value = parsed;
                return true;
            }
            false
        }
    }
}
fn node(ui: &mut egui::Ui, value: &mut Value, id: egui::Id) -> bool {
    if value.is_object() || value.is_array() {
        let mut changed = false;
        let label = if value.is_object() {
            "オブジェクト"
        } else {
            "配列"
        };
        egui::CollapsingHeader::new(label)
            .id_salt(id)
            .show(ui, |ui| {
                changed = show(ui, value, id);
            });
        changed
    } else {
        show(ui, value, id)
    }
}
fn add_field(ui: &mut egui::Ui, id: egui::Id, object: bool) -> Option<(String, Value)> {
    let key_id = id.with("new-key");
    let value_id = id.with("new-value");
    let mut key = ui.data_mut(|data| data.get_temp::<String>(key_id).unwrap_or_default());
    let mut text = ui.data_mut(|data| data.get_temp::<String>(value_id).unwrap_or_default());
    let mut result = None;
    ui.horizontal(|ui| {
        if object {
            ui.add(egui::TextEdit::singleline(&mut key).hint_text("キー"));
        }
        crate::widgets::numeric_input::edit_text(
            ui,
            &mut text,
            crate::widgets::numeric_input::Step::Unit,
            |field| field.hint_text("値（JSON形式）"),
        );
        if ui.button("追加").clicked() && (!object || !key.is_empty()) {
            match tools_core::json::parse(text.as_bytes(), tools_core::csv::MAX_BYTES) {
                Ok(value) => {
                    result = Some((std::mem::take(&mut key), value));
                    text.clear();
                }
                Err(error) => {
                    ui.label(error);
                }
            }
        }
    });
    ui.data_mut(|data| {
        data.insert_temp(key_id, key);
        data.insert_temp(value_id, text);
    });
    result
}
