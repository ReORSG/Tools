use super::set_text;
use eframe::egui;
use serde_json::json;
use tools_desktop::Document;
#[derive(Default)]
pub struct RouteEditor {
    key: String,
    id: u32,
}
impl RouteEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let Ok(mut routes) = tools_core::quest_routes::parse(doc.text.as_bytes()) else {
            return;
        };
        let Some(rows) = routes.as_object_mut() else {
            return;
        };
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .show(ui, |ui| {
                for (key, id) in rows.iter() {
                    ui.horizontal(|ui| {
                        ui.label(key);
                        ui.label(id.to_string());
                        if ui.button("Remove").clicked() {
                            remove = Some(key.clone());
                        }
                    });
                }
            });
        let mut changed = false;
        if let Some(key) = remove {
            rows.shift_remove(&key);
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.key);
            ui.add(egui::DragValue::new(&mut self.id));
            if ui.button("Add route").clicked() {
                if rows.contains_key(&self.key) {
                    *status = "Duplicate route key".into();
                } else {
                    rows.insert(self.key.clone(), json!(self.id));
                    changed = true;
                }
            }
        });
        if changed {
            set_text(doc, &routes, status);
        }
    }
}
