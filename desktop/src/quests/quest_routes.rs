use crate::json_form::set_text;
use eframe::egui;
use serde_json::json;
use tools_desktop::Document;
#[derive(Default)]
pub struct RouteEditor {
    key: String,
    id: u32,
    identity: Option<(std::path::PathBuf, Option<(String, String)>)>,
    names: Vec<String>,
    quests: Vec<u32>,
    query: String,
    candidate_error: String,
}
impl RouteEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let identity = (doc.root().to_owned(), doc.reference.clone());
        if self.identity.as_ref() != Some(&identity)
            || ui.button("Scene・Quest候補を再取得").clicked()
        {
            self.identity = Some(identity);
            self.names.clear();
            self.quests.clear();
            self.candidate_error.clear();
            match tools_desktop::other_documents::route_candidates(doc.root()) {
                Ok(names) => self.names = names,
                Err(error) => self.candidate_error = error,
            }
            match tools_desktop::Editor::Quest.files(doc.root()) {
                Ok(files) => {
                    self.quests = files
                        .iter()
                        .filter_map(|file| {
                            file.strip_prefix("out/quest/")?
                                .strip_suffix(".json")?
                                .parse()
                                .ok()
                        })
                        .collect()
                }
                Err(error) => self.candidate_error = error,
            }
        }
        if !self.candidate_error.is_empty() {
            ui.label(&self.candidate_error);
        }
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
        ui.label("Sceneボタン名を検索");
        ui.text_edit_singleline(&mut self.query);
        let query = self.query.to_lowercase();
        let names = self
            .names
            .iter()
            .filter(|name| name.to_lowercase().contains(&query) && !rows.contains_key(*name))
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt("route-name-candidates")
            .max_height(160.0)
            .show_rows(ui, 22.0, names.len(), |ui, range| {
                for name in &names[range] {
                    ui.selectable_value(&mut self.key, (*name).clone(), *name);
                }
            });
        ui.horizontal(|ui| {
            ui.label(&self.key);
            egui::ComboBox::from_id_salt("route-quest-id")
                .selected_text(if self.id == 0 {
                    "Questを選択".into()
                } else {
                    self.id.to_string()
                })
                .show_ui(ui, |ui| {
                    for id in &self.quests {
                        ui.selectable_value(&mut self.id, *id, id.to_string());
                    }
                });
            if ui
                .add_enabled(
                    self.names.contains(&self.key) && self.quests.contains(&self.id),
                    egui::Button::new("Add route"),
                )
                .clicked()
            {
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
