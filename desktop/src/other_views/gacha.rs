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
    collections: serde_json::Value,
    row_search: String,
}
impl GachaEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let document = (doc.root().to_owned(), doc.file.clone());
        if self.document.as_ref() != Some(&document) {
            self.picker = false;
            self.chosen.clear();
            self.document = Some(document);
            self.collections = tools_desktop::master::character_collections(doc.root());
            self.row_search.clear();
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
            .unwrap_or("Character Masterを選択")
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
        let ids = rarities
            .iter()
            .flat_map(|rarity| table[*rarity].as_array().into_iter().flatten())
            .filter_map(|value| u32::try_from(value.as_u64()?).ok())
            .collect::<Vec<_>>();
        let names = tools_core::character::display_names(&ids, &self.collections);
        if let Ok(summary) = tools_core::gacha::editor_summary(&table) {
            egui::Grid::new("gacha-probability-table")
                .striped(true)
                .show(ui, |ui| {
                    for label in [
                        "レアリティ",
                        "候補数",
                        "通常枠の配分",
                        "1候補あたり",
                        "レア10枠目の配分",
                        "1候補あたり",
                    ] {
                        ui.strong(label);
                    }
                    ui.end_row();
                    for rarity in rarities {
                        let row = &summary["rarities"][rarity];
                        ui.label(rarity);
                        ui.label(row["count"].to_string());
                        ui.label(format!("{}%", summary["normal_weights"][rarity]));
                        ui.label(
                            row["normal_percent_per_character"]
                                .as_f64()
                                .map(|value| format!("{value:.6}%"))
                                .unwrap_or("—".into()),
                        );
                        ui.label(format!("{}%", summary["rare_tenth_weights"][rarity]));
                        ui.label(
                            row["rare_tenth_percent_per_character"]
                                .as_f64()
                                .map(|value| format!("{value:.6}%"))
                                .unwrap_or("—".into()),
                        );
                        ui.end_row();
                    }
                });
        }
        ui.separator();
        ui.horizontal(|ui| {
            for (index, rarity) in rarities.iter().enumerate() {
                ui.selectable_value(
                    &mut self.rarity,
                    index,
                    format!(
                        "{rarity}（{}件）",
                        table[*rarity].as_array().map_or(0, Vec::len)
                    ),
                );
            }
        });
        let rarity = rarities[self.rarity];
        let mut changed = false;
        ui.add(
            egui::TextEdit::singleline(&mut self.row_search)
                .hint_text("候補のID・名前を検索")
                .desired_width(260.0),
        );
        if let Some(rows) = table[rarity].as_array_mut() {
            let mut remove = None;
            let mut swap = None;
            let query = self.row_search.to_lowercase();
            let filtered = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| {
                    row.to_string().contains(&query)
                        || names[row.to_string()]
                            .as_str()
                            .is_some_and(|name| name.to_lowercase().contains(&query))
                })
                .collect::<Vec<_>>();
            egui::ScrollArea::vertical()
                .id_salt("gacha-assigned")
                .max_height((ui.available_height() - 100.0).clamp(100.0, 480.0))
                .show_rows(ui, 28.0, filtered.len(), |ui, range| {
                    for &(index, row) in &filtered[range] {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{}  {}",
                                row,
                                names[row.to_string()].as_str().unwrap_or_default()
                            ));
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                swap = Some((index, index - 1));
                            }
                            if ui
                                .add_enabled(index + 1 < rows.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                swap = Some((index, index + 1));
                            }
                            if ui.button("削除").clicked() {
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
            ui.add(
                egui::TextEdit::singleline(&mut self.candidate)
                    .hint_text("CharacterID（複数指定可）"),
            );
            if ui.button("IDを追加").clicked() {
                let result = doc
                    .reference
                    .as_ref()
                    .ok_or("Select Character Master".into())
                    .and_then(|reference| other_documents::master_ids(doc.root(), reference))
                    .and_then(|ids| {
                        tools_core::gacha::editor_add(
                            &table,
                            rarity,
                            &self
                                .candidate
                                .split(|character: char| {
                                    character == ',' || character.is_whitespace()
                                })
                                .filter(|part| !part.is_empty())
                                .map(str::to_owned)
                                .collect::<Vec<_>>(),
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
            let response = egui::Modal::new(egui::Id::new("gacha-candidate-picker-modal")).show(
                ui.ctx(),
                |ui| {
                    ui.heading(format!("{rarity} の候補を選択"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("CharacterID・名前")
                            .desired_width(350.0),
                    );
                    ui.label(format!("{}件選択", self.chosen.len()));
                    let names =
                        tools_core::character::display_names(&self.available, &self.collections);
                    let query = self.search.to_lowercase();
                    let filtered = self
                        .available
                        .iter()
                        .filter(|id| {
                            id.to_string().contains(&query)
                                || names[id.to_string()]
                                    .as_str()
                                    .is_some_and(|name| name.to_lowercase().contains(&query))
                        })
                        .collect::<Vec<_>>();
                    egui::ScrollArea::vertical()
                        .id_salt("gacha-candidate-picker")
                        .max_height(320.0)
                        .show_rows(ui, 28.0, filtered.len(), |ui, range| {
                            for &id in &filtered[range] {
                                let mut selected = self.chosen.contains(id);
                                if ui
                                    .checkbox(
                                        &mut selected,
                                        format!(
                                            "{id} {}",
                                            names[id.to_string()].as_str().unwrap_or_default()
                                        ),
                                    )
                                    .changed()
                                {
                                    if selected {
                                        self.chosen.insert(*id);
                                    } else {
                                        self.chosen.remove(id);
                                    }
                                }
                            }
                        });
                    if ui
                        .add_enabled(
                            !self.chosen.is_empty(),
                            egui::Button::new("選択した候補を追加"),
                        )
                        .clicked()
                    {
                        let candidates = self.chosen.iter().map(u32::to_string).collect::<Vec<_>>();
                        match doc
                            .reference
                            .as_ref()
                            .ok_or("Select Character Master".into())
                            .and_then(|reference| {
                                other_documents::master_ids(doc.root(), reference)
                            })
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
                },
            );
            if response.should_close() {
                self.picker = false;
            }
        }
        if changed {
            set_text(doc, &table, status);
        }
    }
}
