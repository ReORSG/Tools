use crate::json_form::set_text;
use eframe::egui;
use std::collections::BTreeSet;
use tools_core::gacha::CandidateAction;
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
    focus_search: bool,
}
impl GachaEditor {
    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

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
        tools_desktop::master::load_character_records(doc.root(), &ids, &mut self.collections);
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
        let row_search = crate::list_ui::search(
            ui,
            "gacha-assigned-search",
            &mut self.row_search,
            "登録済みのID・名前を検索",
            !self.picker && std::mem::take(&mut self.focus_search),
            false,
        );
        if let Some(rows) = table[rarity].as_array_mut() {
            let mut action = None;
            let query = crate::list_ui::SearchQuery::new(&self.row_search);
            let filtered = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| {
                    query.matches(&format!(
                        "{} {}",
                        row,
                        names[row.to_string()].as_str().unwrap_or_default()
                    ))
                })
                .collect::<Vec<_>>();
            ui.label(format!("表示 {} / {}件", filtered.len(), rows.len()));
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("gacha-assigned")
                .max_height((ui.available_height() - 100.0).clamp(100.0, 480.0));
            if row_search.changed {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.show_rows(ui, 28.0, filtered.len(), |ui, range| {
                for &(index, row) in &filtered[range] {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("削除").clicked() {
                                action = Some((CandidateAction::Remove, index));
                            }
                            if ui
                                .add_enabled(index + 1 < rows.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                action = Some((CandidateAction::Down, index));
                            }
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                action = Some((CandidateAction::Up, index));
                            }
                            let label = format!(
                                "{}  {}",
                                row,
                                names[row.to_string()].as_str().unwrap_or_default()
                            );
                            ui.add_sized(
                                [ui.available_width().max(1.0), 28.0],
                                egui::Label::new(&label).truncate(),
                            )
                            .on_hover_text(label);
                        });
                    });
                }
            });
            if let Some((action, index)) = action {
                changed |= action.apply(rows, index);
            }
        }
        ui.horizontal(|ui| {
            let input = crate::widgets::numeric_input::edit_text(
                ui,
                &mut self.candidate,
                crate::widgets::numeric_input::Step::Unsigned,
                |field| field.hint_text("CharacterID（複数指定可）"),
            )
            .response;
            let enter = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(
                    !self.candidate.trim().is_empty(),
                    egui::Button::new("IDを追加"),
                )
                .clicked()
                || enter && !self.candidate.trim().is_empty()
            {
                let result = doc
                    .reference
                    .as_ref()
                    .ok_or("Character Masterを選択してください".into())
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
                .ok_or("Character Masterを選択してください".into())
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
                    self.focus_search = true;
                }
                Err(error) => *status = error,
            }
        }
        if self.picker {
            tools_desktop::master::load_character_records(
                doc.root(),
                &self.available,
                &mut self.collections,
            );
            let response = egui::Modal::new(egui::Id::new("gacha-candidate-picker-modal")).show(
                ui.ctx(),
                |ui| {
                    ui.heading(format!("{rarity} の候補を選択"));
                    ui.set_width((ui.ctx().screen_rect().width() - 48.0).clamp(1.0, 560.0));
                    let search = crate::list_ui::search(
                        ui,
                        "gacha-candidate-search",
                        &mut self.search,
                        "CharacterID・名前",
                        std::mem::take(&mut self.focus_search),
                        false,
                    );
                    let names =
                        tools_core::character::display_names(&self.available, &self.collections);
                    let query = crate::list_ui::SearchQuery::new(&self.search);
                    let filtered = self
                        .available
                        .iter()
                        .filter(|id| {
                            query.matches(&format!(
                                "{} {}",
                                id,
                                names[id.to_string()].as_str().unwrap_or_default()
                            ))
                        })
                        .collect::<Vec<_>>();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!(
                            "表示 {} / {}件・{}件選択",
                            filtered.len(),
                            self.available.len(),
                            self.chosen.len()
                        ));
                        if ui
                            .add_enabled(!filtered.is_empty(), egui::Button::new("表示中を全選択"))
                            .clicked()
                        {
                            self.chosen.extend(filtered.iter().map(|id| **id));
                        }
                        if ui
                            .add_enabled(!self.chosen.is_empty(), egui::Button::new("選択を全解除"))
                            .clicked()
                        {
                            self.chosen.clear();
                        }
                    });
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("gacha-candidate-picker")
                        .max_height((ui.ctx().screen_rect().height() - 200.0).clamp(80.0, 320.0));
                    if search.changed {
                        scroll = scroll.vertical_scroll_offset(0.0);
                    }
                    scroll.show_rows(ui, 28.0, filtered.len(), |ui, range| {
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
                            .ok_or("Character Masterを選択してください".into())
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
