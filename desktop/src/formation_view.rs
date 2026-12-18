use eframe::egui;
use tools_core::formation;
use tools_desktop::Document;

#[derive(Default)]
pub struct FormationEditor {
    selected: usize,
    source: Option<u8>,
    search: String,
}

impl FormationEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let formations = match formation::editor_import_draft(&document.text) {
            Ok(rows) => rows,
            Err(error) => {
                ui.label(error);
                return;
            }
        };
        self.selected = self.selected.min(formations.len() - 1);
        let Ok(mut rows) = serde_json::to_value(&formations) else {
            return;
        };
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let list_width = (rect.width() * 0.24).max(160.0).min(rect.width() * 0.40);
        let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(list_width, rect.height()));
        let right_rect =
            egui::Rect::from_min_max(egui::pos2(left_rect.right() + 10.0, rect.top()), rect.max);
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("formation-list")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("formation-detail")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        let mut changed = self.list(&mut left, &mut rows);
        changed |= egui::ScrollArea::vertical()
            .id_salt("formation-detail-scroll")
            .show(&mut right, |ui| self.detail(ui, &mut rows, status))
            .inner;
        if changed {
            apply_rows(document, rows, self.selected, status);
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, rows: &mut serde_json::Value) -> bool {
        let formations = rows.as_array_mut().unwrap();
        let mut changed = false;
        ui.strong(format!("編成一覧 {}件", formations.len()));
        ui.horizontal_wrapped(|ui| {
            if ui.button("新規").clicked(){let id=formations.len()+1;formations.push(serde_json::json!({"id":id,"name":format!("フォーメーション {id}"),"description":"","positions":[]}));self.selected=id-1;self.source=None;self.search.clear();changed=true;}
            if ui.button("複製").clicked(){let mut copy=formations[self.selected].clone();let name=copy["name"].as_str().unwrap_or_default();let suffix=" のコピー";let mut prefix=String::new();for ch in name.chars(){if prefix.encode_utf16().count()+ch.len_utf16()+suffix.encode_utf16().count()>20{break;}prefix.push(ch);}copy["name"]=serde_json::json!(format!("{prefix}{suffix}"));copy["id"]=serde_json::json!(formations.len()+1);formations.push(copy);self.selected=formations.len()-1;self.source=None;changed=true;}
            if ui.add_enabled(formations.len()>1,egui::Button::new("削除")).clicked()&&rfd::MessageDialog::new().set_title("編成削除").set_description("選択中の編成を削除しますか？").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{formations.remove(self.selected);self.selected=self.selected.min(formations.len()-1);self.source=None;changed=true;}
        });
        ui.horizontal(|ui| {
            for (label, target) in [
                ("前へ", self.selected.checked_sub(1)),
                (
                    "後へ",
                    (self.selected + 1 < formations.len()).then_some(self.selected + 1),
                ),
            ] {
                if ui
                    .add_enabled(target.is_some(), egui::Button::new(label))
                    .clicked()
                    && let Some(target) = target
                {
                    formations.swap(self.selected, target);
                    self.selected = target;
                    changed = true;
                }
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("編成名を検索")
                .desired_width(f32::INFINITY),
        );
        let query = self.search.to_lowercase();
        let filtered = formations
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&query)
            })
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical().show_rows(ui, 42.0, filtered.len(), |ui, range| {
            for &(index, row) in &filtered[range] {
                let label = format!(
                    "{}  {}\n{} / 5マス",
                    index + 1,
                    row["name"].as_str().unwrap_or_default(),
                    row["positions"].as_array().map_or(0, Vec::len)
                );
                if ui
                    .add_sized(
                        [ui.available_width(), 42.0],
                        egui::Button::new(label)
                            .selected(self.selected == index)
                            .wrap_mode(egui::TextWrapMode::Truncate),
                    )
                    .clicked()
                {
                    self.selected = index;
                    self.source = None;
                }
            }
        });
        changed
    }

    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        rows: &mut serde_json::Value,
        status: &mut String,
    ) -> bool {
        let row = &mut rows[self.selected];
        let mut changed = false;
        ui.heading(format!("編成 {}", self.selected + 1));
        egui::Grid::new("formation-metadata").show(ui, |ui| {
            for (key, label, limit) in [("name", "名前", 20), ("description", "説明", 256)] {
                let mut text = row[key].as_str().unwrap_or_default().to_owned();
                ui.label(label);
                let response = if key == "name" {
                    ui.add(egui::TextEdit::singleline(&mut text).desired_width(400.0))
                } else {
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .desired_width(400.0)
                            .desired_rows(2),
                    )
                };
                if response.changed() {
                    row[key] = serde_json::json!(text);
                    changed = true;
                }
                ui.label(format!("{} / {limit}", text.encode_utf16().count()));
                ui.end_row();
            }
        });
        ui.separator();
        let slots = row["positions"].as_array().unwrap().clone();
        let count = slots.len();
        if self.source.is_some_and(|grid| {
            !slots
                .iter()
                .any(|position| position["grid"].as_u64() == Some(u64::from(grid)))
        }) {
            self.source = None;
        }
        let mut add = None;
        let mut movement = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(format!("配置 {count} / 5"));
                let size = (ui.available_width() * 0.48 / 3.0).clamp(55.0, 110.0);
                egui::Grid::new("formation-board").show(ui, |ui| {
                    for row in [[9, 8, 7], [6, 5, 4], [3, 2, 1]] {
                        for grid in row {
                            let occupied = slots
                                .iter()
                                .any(|position| position["grid"].as_u64() == Some(u64::from(grid)));
                            let response = ui.add_sized(
                                [size, size],
                                egui::Button::new(format!(
                                    "{grid}\n{}",
                                    if occupied { "配置済み" } else { "空き" }
                                ))
                                .selected(self.source == Some(grid))
                                .sense(egui::Sense::click_and_drag()),
                            );
                            if occupied {
                                response.dnd_set_drag_payload(grid);
                            }
                            if let Some(source) = response.dnd_release_payload::<u8>()
                                && *source != grid
                            {
                                movement = Some((*source, grid));
                            }
                            if response.clicked() {
                                if occupied {
                                    self.source = Some(grid);
                                } else if count < 5 {
                                    add = Some(grid);
                                } else {
                                    *status = "配置できるのは5マスまでです。".into();
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.label("空きマスをクリックして追加・配置済みマスをドラッグして移動");
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.strong("配置効果");
                if let Some(source) = self.source {
                    if let Some(position) = row["positions"].as_array_mut().and_then(|positions| {
                        positions
                            .iter_mut()
                            .find(|position| position["grid"].as_u64() == Some(u64::from(source)))
                    }) {
                        ui.label(format!("選択中のマス {source}"));
                        changed |= effect_fields(ui, position, source);
                    }
                } else {
                    ui.label("マスを選択すると効果を編集できます。");
                }
            });
        });
        if let Some(grid) = add {
            row["positions"]
                .as_array_mut()
                .unwrap()
                .push(default_position(grid));
            self.source = Some(grid);
            changed = true;
        }
        if let Some((source, target)) = movement {
            match serde_json::from_value::<formation::EditorFormation>(row.clone())
                .map_err(|e| e.to_string())
                .and_then(|value| formation::editor_move(value, source, target))
            {
                Ok(result) => {
                    *row = result["formation"].clone();
                    self.source = Some(target);
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        if let Some(source) = self.source
            && ui.button("選択マスの配置解除").clicked()
        {
            row["positions"]
                .as_array_mut()
                .unwrap()
                .retain(|position| position["grid"].as_u64() != Some(u64::from(source)));
            self.source = None;
            changed = true;
        }
        changed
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
