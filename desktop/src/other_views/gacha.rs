use super::set_text;
use eframe::egui;
use tools_desktop::{Document, Editor, other_documents};
#[derive(Default)]
pub struct GachaEditor {
    candidate: String,
    rarity: usize,
}
impl GachaEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let Ok(files) = Editor::Character.files(doc.root()) else {
            return;
        };
        let selected = doc
            .reference
            .as_ref()
            .map(|entry| entry.0.as_str())
            .unwrap_or("Select Character Master")
            .to_owned();
        egui::ComboBox::from_id_salt("gacha-master")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for file in files {
                    if ui.button(&file).clicked()
                        && let Err(error) = doc.set_master(&file)
                    {
                        *status = error;
                    }
                }
            });
        let Ok(mut table) =
            tools_core::json::parse(doc.text.as_bytes(), tools_core::gacha::MAX_TABLE_BYTES)
        else {
            return;
        };
        let rarities = tools_core::gacha::RARITIES;
        ui.horizontal(|ui| {
            for (index, rarity) in rarities.iter().enumerate() {
                ui.selectable_value(&mut self.rarity, index, *rarity);
            }
        });
        let rarity = rarities[self.rarity];
        let mut changed = false;
        if let Some(rows) = table[rarity].as_array_mut() {
            let mut remove = None;
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    for (index, row) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(row.to_string());
                            if ui.button("Remove").clicked() {
                                remove = Some(index);
                            }
                        });
                    }
                });
            if let Some(index) = remove {
                rows.remove(index);
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.candidate);
            if ui.button("Add CharacterID").clicked() {
                let result = doc
                    .reference
                    .as_ref()
                    .ok_or("Select Character Master".into())
                    .and_then(|reference| other_documents::master_ids(doc.root(), reference))
                    .and_then(|ids| {
                        tools_core::gacha::editor_add(
                            &table,
                            rarity,
                            std::slice::from_ref(&self.candidate),
                            &ids,
                        )
                    });
                match result {
                    Ok(value) => {
                        table = value;
                        changed = true;
                        self.candidate.clear();
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if let Ok(summary) = tools_core::gacha::editor_summary(&table) {
            ui.label(summary["rarities"][rarity].to_string());
        }
        if changed {
            set_text(doc, &table, status);
        }
    }
}
