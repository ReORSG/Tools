use eframe::egui;
use tools_core::formation;
use tools_desktop::Document;

#[derive(Default)]
pub struct FormationEditor {
    selected: usize,
    source: Option<u8>,
}

impl FormationEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let Ok(mut formations) = formation::editor_import(&document.text) else {
            return;
        };
        self.selected = self.selected.min(formations.len() - 1);
        let Ok(rows) = serde_json::to_value(&formations) else {
            return;
        };
        egui::ComboBox::from_id_salt("formation-row")
            .selected_text(rows[self.selected]["name"].as_str().unwrap_or_default())
            .show_ui(ui, |ui| {
                for (index, row) in rows.as_array().unwrap().iter().enumerate() {
                    if ui
                        .selectable_value(
                            &mut self.selected,
                            index,
                            row["name"].as_str().unwrap_or_default(),
                        )
                        .changed()
                    {
                        self.source = None;
                    }
                }
            });
        let positions = rows[self.selected]["positions"].as_array().unwrap();
        let occupied = |grid: u8| {
            positions
                .iter()
                .any(|position| position["grid"].as_u64() == Some(u64::from(grid)))
        };
        if self.source.is_some_and(|grid| !occupied(grid)) {
            self.source = None;
        }
        let mut movement = None;
        egui::Grid::new("formation-board").show(ui, |ui| {
            for row in [[9, 8, 7], [6, 5, 4], [3, 2, 1]] {
                for grid in row {
                    let label = if occupied(grid) {
                        format!("{grid}  Occupied")
                    } else {
                        format!("{grid}  Empty")
                    };
                    let response = ui.add_sized(
                        [100.0, 48.0],
                        egui::Button::new(label)
                            .selected(self.source == Some(grid))
                            .sense(egui::Sense::click_and_drag()),
                    );
                    if occupied(grid) {
                        response.dnd_set_drag_payload(grid);
                    }
                    if let Some(source) = response.dnd_release_payload::<u8>()
                        && *source != grid
                    {
                        movement = Some((*source, grid));
                    }
                    if response.clicked() {
                        if let Some(source) = self.source.take() {
                            if source != grid {
                                movement = Some((source, grid));
                            }
                        } else if occupied(grid) {
                            self.source = Some(grid);
                        }
                    }
                }
                ui.end_row();
            }
        });
        if let Some((source, target)) = movement {
            let result = formation::editor_move(formations[self.selected].clone(), source, target)
                .and_then(|result| {
                    serde_json::from_value(result["formation"].clone())
                        .map_err(|error| error.to_string())
                })
                .and_then(|value| {
                    formations[self.selected] = value;
                    formation::editor_csv(formations, true)
                });
            match result {
                Ok(text) => {
                    document.text = text;
                    self.source = None;
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
    }
}
