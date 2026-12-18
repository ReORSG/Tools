use eframe::egui;
use tools_desktop::{Document, master};

#[derive(Default)]
pub struct MasterEditor {
    selected: usize,
    row_focus: Option<egui::Id>,
    search: String,
    variant: u32,
    flag: u32,
    base: u32,
    character_preview: crate::atlas_view::AtlasView,
    preview_identity: Option<(std::path::PathBuf, String)>,
}

impl MasterEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let Some(columns) = master::columns(document.editor) else {
            return;
        };
        let Ok(mut rows) = master::rows(document.editor, document.text.as_bytes()) else {
            return;
        };
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        ui.horizontal(|ui| {
            ui.label("検索");
            ui.text_edit_singleline(&mut self.search);
        });
        let search = self.search.to_lowercase();
        let matches = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.iter().any(|cell| cell.to_lowercase().contains(&search)))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let navigation = self
            .row_focus
            .filter(|id| ui.ctx().memory(|m| m.has_focus(*id)))
            .and_then(|_| {
                let current = matches.iter().position(|index| *index == self.selected)?;
                let last = matches.len().checked_sub(1)?;
                [
                    (egui::Key::ArrowUp, current.saturating_sub(1)),
                    (egui::Key::ArrowDown, (current + 1).min(last)),
                    (egui::Key::Home, 0),
                    (egui::Key::End, last),
                ]
                .into_iter()
                .find_map(|(key, index)| {
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                        .then_some(index)
                })
            });
        let mut list = egui::ScrollArea::vertical()
            .id_salt("master-rows")
            .max_height(160.0);
        if let Some(index) = navigation {
            self.selected = matches[index];
            list = list.vertical_scroll_offset(index as f32 * (20.0 + ui.spacing().item_spacing.y));
        }
        list.show_rows(ui, 20.0, matches.len(), |ui, range| {
            for &index in &matches[range] {
                let label = rows[index].first().map(String::as_str).unwrap_or("");
                let response = ui.selectable_value(&mut self.selected, index, label);
                if response.clicked() || navigation.is_some() && self.selected == index {
                    response.request_focus();
                    self.row_focus = Some(response.id);
                }
            }
        });
        if document.editor == tools_desktop::Editor::Character {
            ui.collapsing("BP別統計", |ui| match tools_core::character::bp_statistics(
                &serde_json::json!(&rows),
            ) {
                Ok(stats) => {
                    ui.label(format!(
                        "対象 {} / 除外 {}",
                        stats["included"], stats["excluded"]
                    ));
                    if let Some(groups) = stats["groups"].as_array() {
                        egui::ScrollArea::vertical()
                            .id_salt("bp-statistics")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for group in groups {
                                    ui.label(format!("BP {} / {}件", group["bp"], group["count"]));
                                    if let Some(fields) = group["fields"].as_array() {
                                        for (name, value) in ["HP", "Attack", "Defence", "Speed"]
                                            .into_iter()
                                            .zip(fields)
                                        {
                                            ui.label(format!(
                                                "{name}: 平均 {} / 中央 {} / 最大 {} / 最小 {}",
                                                value["mean"],
                                                value["median"],
                                                value["max"],
                                                value["min"]
                                            ));
                                        }
                                    }
                                }
                            });
                    }
                }
                Err(error) => {
                    ui.label(error);
                }
            });
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(format!("Rows: {}", rows.len()));
            if !rows.is_empty() {
                ui.add(
                    egui::DragValue::new(&mut self.selected)
                        .range(0..=rows.len() - 1)
                        .prefix("Row index: "),
                );
            }
            if ui
                .add_enabled(document.writable(), egui::Button::new("Add row"))
                .clicked()
            {
                rows.push(vec![String::new(); columns.len()]);
                self.selected = rows.len() - 1;
                changed = true;
            }
            if ui
                .add_enabled(
                    document.writable() && !rows.is_empty(),
                    egui::Button::new("Delete row"),
                )
                .clicked()
            {
                rows.remove(self.selected);
                self.selected = self.selected.min(rows.len().saturating_sub(1));
                changed = true;
            }
        });
        if let Some(row) = rows.get_mut(self.selected) {
            egui::Grid::new("master-fields")
                .num_columns(2)
                .show(ui, |ui| {
                    for (column, cell) in columns.iter().zip(row) {
                        ui.label(*column);
                        changed |= ui
                            .add_enabled(document.writable(), egui::TextEdit::singleline(cell))
                            .changed();
                        ui.end_row();
                    }
                });
        }
        if document.editor == tools_desktop::Editor::Character && !rows.is_empty() {
            ui.collapsing("CharacterIDの組み立て", |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.variant)
                        .range(0..=99)
                        .prefix("BP違い識別 "),
                );
                ui.add(
                    egui::DragValue::new(&mut self.flag)
                        .range(0..=2)
                        .prefix("種別 "),
                );
                ui.add(
                    egui::DragValue::new(&mut self.base)
                        .range(1000..=9999)
                        .prefix("基礎ID "),
                );
                if ui
                    .add_enabled(document.writable(), egui::Button::new("IDへ反映"))
                    .clicked()
                {
                    match tools_core::character::apply_id(
                        &serde_json::json!(&rows),
                        self.selected,
                        self.variant,
                        self.flag,
                        self.base,
                    ) {
                        Ok(value) => {
                            let row = &value[self.selected];
                            rows[self.selected][0] = row[0].to_string();
                            if self.variant != 0 {
                                rows[self.selected][2] = row[2].to_string();
                            }
                            changed = true;
                        }
                        Err(error) => *status = error,
                    }
                }
            });
            let id = &rows[self.selected][0];
            let identity = (document.root().to_owned(), id.clone());
            if self.preview_identity.as_ref() != Some(&identity) {
                self.character_preview = Default::default();
                self.preview_identity = None;
            }
            ui.collapsing("キャラクター素材プレビュー", |ui| {
                if ui.button("素材を読み込む").clicked() {
                    let result = (|| -> Result<(), String> {
                        let id = id.parse::<u32>().map_err(|_| "Invalid CharacterID")?;
                        let collection = format!("assets/memorial/json/collection/{id}.json");
                        let bytes = tools_platform::read::read_at(
                            document.root(),
                            &collection,
                            tools_platform::read::MAX_READ,
                        )
                        .map_err(|error| format!("{collection}: {error}"))?;
                        let record =
                            tools_core::json::parse(&bytes, tools_platform::read::MAX_READ)?;
                        let relative = tools_core::character::preview_path(&record)?;
                        self.character_preview.open(document.root(), &relative)?;
                        self.preview_identity = Some(identity);
                        Ok(())
                    })();
                    if let Err(error) = result {
                        *status = error;
                    }
                }
                if self.preview_identity.is_some() {
                    self.character_preview.show(ui, document.root(), status);
                }
            });
        }
        if changed {
            match tools_core::csv::encode(columns, &rows, false, false, tools_core::csv::MAX_BYTES)
            {
                Ok(text) => {
                    document.text = text;
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
    }
}
