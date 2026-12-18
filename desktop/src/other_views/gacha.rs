use super::set_text;
use eframe::egui;
use std::collections::BTreeSet;
use tools_desktop::{Document, Editor, other_documents};
#[derive(Default)]
pub struct GachaEditor {
    candidate: String,
    rarity: usize,
    available: Vec<u32>,
    chosen: BTreeSet<u32>,
    search: String,
    picker: bool,
    document: Option<(std::path::PathBuf, String)>,
}
impl GachaEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let document = (doc.root().to_owned(), doc.file.clone());
        if self.document.as_ref() != Some(&document) {
            self.picker = false;
            self.chosen.clear();
            self.document = Some(document);
        }
        let Ok(files) = Editor::Character.files(doc.root()) else {
            return;
        };
        if doc.reference.is_none() {
            let preferred = tools_core::tool_catalog::default_master_path("character").ok();
            let selected = preferred
                .as_ref()
                .filter(|path| files.contains(path))
                .or_else(|| (files.len() == 1).then(|| &files[0]));
            if let Some(file) = selected
                && let Err(error) = doc.set_master(file)
            {
                *status = error;
            }
        }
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
                    if ui.button(&file).clicked() {
                        match doc.set_master(&file) {
                            Ok(()) => {
                                self.picker = false;
                                self.chosen.clear();
                            }
                            Err(error) => *status = error,
                        }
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
            let mut swap = None;
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    for (index, row) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(row.to_string());
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                swap = Some((index, index - 1));
                            }
                            if ui
                                .add_enabled(index + 1 < rows.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                swap = Some((index, index + 1));
                            }
                            if ui.button("Remove").clicked() {
                                remove = Some(index);
                            }
                        });
                    }
                });
            if let Some(index) = remove {
                rows.remove(index);
                changed = true;
            } else if let Some((first, second)) = swap {
                rows.swap(first, second);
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
        if ui.button("CSVから候補を選択").clicked() {
            match doc
                .reference
                .as_ref()
                .ok_or("Select Character Master".into())
                .and_then(|reference| other_documents::master_ids(doc.root(), reference))
            {
                Ok(ids) => {
                    let assigned: BTreeSet<_> = rarities
                        .iter()
                        .flat_map(|key| table[*key].as_array().into_iter().flatten())
                        .filter_map(|value| value.as_u64())
                        .collect();
                    self.available = ids
                        .into_iter()
                        .filter(|id| !assigned.contains(&u64::from(*id)))
                        .collect();
                    self.chosen.clear();
                    self.search.clear();
                    self.picker = true;
                }
                Err(error) => *status = error,
            }
        }
        if self.picker {
            ui.text_edit_singleline(&mut self.search);
            egui::ScrollArea::vertical()
                .id_salt("gacha-candidate-picker")
                .max_height(180.0)
                .show(ui, |ui| {
                    for id in self
                        .available
                        .iter()
                        .filter(|id| id.to_string().contains(&self.search))
                    {
                        let mut selected = self.chosen.contains(id);
                        if ui.checkbox(&mut selected, id.to_string()).changed() {
                            if selected {
                                self.chosen.insert(*id);
                            } else {
                                self.chosen.remove(id);
                            }
                        }
                    }
                });
            if ui.button("選択した候補を追加").clicked() {
                let candidates = self.chosen.iter().map(u32::to_string).collect::<Vec<_>>();
                match doc
                    .reference
                    .as_ref()
                    .ok_or("Select Character Master".into())
                    .and_then(|reference| other_documents::master_ids(doc.root(), reference))
                    .and_then(|ids| {
                        tools_core::gacha::editor_add(&table, rarity, &candidates, &ids)
                    }) {
                    Ok(value) => {
                        table = value;
                        changed = true;
                        self.picker = false;
                    }
                    Err(error) => *status = error,
                }
            }
            if ui.button("キャンセル").clicked() {
                self.picker = false;
            }
        }
        if let Ok(summary) = tools_core::gacha::editor_summary(&table) {
            ui.label(summary["rarities"][rarity].to_string());
        }
        if changed {
            set_text(doc, &table, status);
        }
    }
}
