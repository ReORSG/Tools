use eframe::egui;
use tools_core::formation;
use tools_desktop::Document;

pub struct FormationEditor {
    selected: usize,
    source: Option<u8>,
    new_grid: u8,
}

impl Default for FormationEditor {
    fn default() -> Self {
        Self {
            selected: 0,
            source: None,
            new_grid: 1,
        }
    }
}
impl FormationEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let Ok(mut formations) = formation::editor_import_draft(&document.text) else {
            return;
        };
        self.selected = self.selected.min(formations.len() - 1);
        let Ok(mut rows) = serde_json::to_value(&formations) else {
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
        let mut changed = false;
        ui.horizontal(|ui|{
            ui.label("Initial / new grid");ui.add(egui::DragValue::new(&mut self.new_grid).range(1..=9));
            if ui.button("New formation").clicked(){let id=rows.as_array().unwrap().len()+1;rows.as_array_mut().unwrap().push(serde_json::json!({"id":id,"name":format!("フォーメーション {id}"),"description":"","positions":[default_position(self.new_grid)]}));self.selected=id-1;self.source=Some(self.new_grid);changed=true;}
            if ui.button("Duplicate formation").clicked(){let mut copy=rows[self.selected].clone();let id=rows.as_array().unwrap().len()+1;copy["id"]=serde_json::json!(id);rows.as_array_mut().unwrap().push(copy);self.selected=id-1;self.source=None;changed=true;}
            if ui.add_enabled(rows.as_array().unwrap().len()>1,egui::Button::new("Delete formation")).clicked(){rows.as_array_mut().unwrap().remove(self.selected);self.selected=self.selected.min(rows.as_array().unwrap().len()-1);self.source=None;changed=true;}
        });
        if changed {
            apply_rows(document, rows, self.selected, status);
            return;
        }
        ui.horizontal(|ui| {
            let count = rows.as_array().map_or(0, Vec::len);
            for (label, target) in [
                ("前へ", self.selected.checked_sub(1)),
                (
                    "後へ",
                    (self.selected + 1 < count).then_some(self.selected + 1),
                ),
            ] {
                if ui
                    .add_enabled(target.is_some(), egui::Button::new(label))
                    .clicked()
                    && let Some(target) = target
                    && let Some(formations) = rows.as_array_mut()
                {
                    formations.swap(self.selected, target);
                    self.selected = target;
                    changed = true;
                }
            }
        });
        if changed {
            apply_rows(document, rows, self.selected, status);
            return;
        }
        let mut name = rows[self.selected]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let mut description = rows[self.selected]["description"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        ui.horizontal(|ui| {
            ui.label("Name");
            if ui.text_edit_singleline(&mut name).changed() {
                rows[self.selected]["name"] = serde_json::json!(name);
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Description");
            if ui.text_edit_multiline(&mut description).changed() {
                rows[self.selected]["description"] = serde_json::json!(description);
                changed = true;
            }
        });
        let slots = rows[self.selected]["positions"].as_array_mut().unwrap();
        let available = slots.len() < 5
            && !slots
                .iter()
                .any(|position| position["grid"].as_u64() == Some(u64::from(self.new_grid)));
        if ui
            .add_enabled(available, egui::Button::new("Add position"))
            .clicked()
        {
            slots.push(default_position(self.new_grid));
            self.source = Some(self.new_grid);
            changed = true;
        }
        if let Some(source) = self.source {
            if ui
                .add_enabled(
                    slots.len() > 1,
                    egui::Button::new("Remove selected position"),
                )
                .clicked()
            {
                slots.retain(|position| position["grid"].as_u64() != Some(u64::from(source)));
                self.source = None;
                changed = true;
            }
            if let Some(position) = slots
                .iter_mut()
                .find(|position| position["grid"].as_u64() == Some(u64::from(source)))
            {
                ui.collapsing("Position effect", |ui| {
                    changed |= effect_fields(ui, position, source);
                });
            }
        }
        if changed {
            apply_rows(document, rows, self.selected, status);
            return;
        }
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

fn default_position(grid: u8) -> serde_json::Value {
    serde_json::json!({"grid":grid,"enabled":false,"scope":"BATTLE","condition_id":0,"attack_correction":0,"defense_correction":0,"speed_correction":0,"skill_activation_correction":0,"skill_power_correction":0})
}
fn effect_fields(ui: &mut egui::Ui, position: &mut serde_json::Value, grid: u8) -> bool {
    let mut enabled = position["enabled"] == true;
    let mut changed = ui.checkbox(&mut enabled, "Enable effect").changed();
    if changed {
        if !enabled {
            *position = default_position(grid);
        } else {
            position["enabled"] = serde_json::json!(true);
        }
    }
    if !enabled {
        return changed;
    }
    let mut scope = position["scope"].as_str().unwrap_or("BATTLE").to_owned();
    egui::ComboBox::from_id_salt("scope")
        .selected_text(&scope)
        .show_ui(ui, |ui| {
            for value in ["BATTLE", "CB", "BOTH"] {
                changed |= ui
                    .selectable_value(&mut scope, value.into(), value)
                    .changed();
            }
        });
    position["scope"] = serde_json::json!(scope);
    let mut condition = position["condition_id"].as_u64().unwrap_or(0) as usize;
    let conditions = ["ALL", "SLASH", "PIERCE", "STRIKE", "RANGED"];
    egui::ComboBox::from_id_salt("condition")
        .selected_text(conditions[condition.min(4)])
        .show_ui(ui, |ui| {
            for (index, label) in conditions.iter().enumerate() {
                changed |= ui.selectable_value(&mut condition, index, *label).changed();
            }
        });
    position["condition_id"] = serde_json::json!(condition);
    for key in [
        "attack_correction",
        "defense_correction",
        "speed_correction",
        "skill_activation_correction",
        "skill_power_correction",
    ] {
        ui.horizontal(|ui| {
            ui.label(key);
            let mut value = position[key].as_i64().unwrap_or(0);
            if ui
                .add(egui::DragValue::new(&mut value).range(-10..=10))
                .changed()
            {
                position[key] = serde_json::json!(value);
                changed = true;
            }
        });
    }
    changed
}
fn apply_rows(
    document: &mut Document,
    rows: serde_json::Value,
    selected: usize,
    status: &mut String,
) {
    let result = serde_json::from_value::<Vec<formation::EditorFormation>>(rows)
        .map_err(|e| e.to_string())
        .and_then(|rows| formation::editor_renumber(rows, Some(selected)))
        .and_then(|result| {
            serde_json::from_value(result["formations"].clone()).map_err(|e| e.to_string())
        })
        .and_then(|rows| formation::editor_csv(rows, true));
    match result {
        Ok(text) => {
            document.text = text;
            status.clear();
        }
        Err(error) => *status = error,
    }
}
