use eframe::egui;
use serde_json::{Value, json};
use std::path::Path;
use tools_core::quest;

#[derive(Default)]
pub(super) struct PlacementEditor {
    wave: String,
    selected: String,
    enemy_id: Option<u64>,
    catalog: Vec<(u64, String)>,
    search: String,
    tsv: String,
    replace_drops: bool,
}

impl PlacementEditor {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        document: &mut Value,
        wave: &str,
        status: &mut String,
    ) -> bool {
        if self.wave != wave {
            self.wave = wave.to_owned();
            self.selected.clear();
        }
        let mode = quest::wave_mode(&document[wave]).to_owned();
        if mode != "fixed" && mode != "auto" {
            return false;
        }
        let occupied = quest::occupied_slots(&document[wave]);
        let enemies = quest::wave_enemies(&document[wave]);
        let mut changed = false;
        ui.horizontal(|ui| {
            let mut next = mode.as_str();
            ui.selectable_value(&mut next, "fixed", "固定配置");
            ui.selectable_value(&mut next, "auto", "自動配置");
            if next != mode
                && rfd::MessageDialog::new()
                    .set_title("配置方法の変更")
                    .set_description("配置方法を変更すると、このWaveの敵配置が初期化されます。")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                match quest::editor_wave_change(document, wave, "mode", Some(next)) {
                    Ok(result) => {
                        *document = result["document"].clone();
                        self.selected.clear();
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if changed {
            return true;
        }
        if mode == "fixed" {
            egui::Grid::new("quest-placement-grid")
                .num_columns(3)
                .show(ui, |ui| {
                    for slot in (1..=9).rev() {
                        let key = occupied
                            .get(&slot)
                            .cloned()
                            .unwrap_or_else(|| slot.to_string());
                        let label = occupied
                            .get(&slot)
                            .map(|owner| format!("{slot}: Enemy {}", enemies[owner]["id"]))
                            .unwrap_or_else(|| format!("{slot}: 空き"));
                        if ui.selectable_label(self.selected == key, label).clicked() {
                            self.selected = key;
                        }
                        if (slot - 1).is_multiple_of(3) {
                            ui.end_row();
                        }
                    }
                });
        } else {
            ui.horizontal(|ui| {
                for field in ["min_count", "max_count"] {
                    if let Some(mut count) = document[wave]["placement"][field].as_u64() {
                        ui.label(field);
                        if ui
                            .add(egui::DragValue::new(&mut count).range(1..=9))
                            .changed()
                        {
                            document[wave]["placement"][field] = json!(count);
                            changed = true;
                        }
                    }
                }
            });
            if ui.button("新しい敵候補").clicked() {
                self.selected.clear();
            }
        }
        if let Some(rows) = enemies.as_object() {
            for (key, enemy) in rows {
                if ui
                    .selectable_label(
                        self.selected == *key,
                        format!("{key}: Enemy {}", enemy["id"]),
                    )
                    .clicked()
                {
                    self.selected.clone_from(key);
                }
            }
        }
        self.show_catalog(ui, root, status);
        let placement_selected = mode == "auto" || !self.selected.is_empty();
        if ui
            .add_enabled(
                placement_selected && self.enemy_id.is_some(),
                egui::Button::new("選択した敵を配置／変更"),
            )
            .clicked()
            && let Some(id) = self.enemy_id
        {
            let mut candidate = document.clone();
            match self.place(&mut candidate, wave, &mode, id) {
                Ok(()) => {
                    *document = candidate;
                    changed = true;
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
        changed | self.edit_enemy(ui, document, wave, &mode, status)
    }

    fn show_catalog(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if ui.button("敵素材一覧を取得").clicked() {
            match tools_desktop::quest_generation::enemy_catalog(root) {
                Ok(catalog) => {
                    self.catalog = catalog["entries"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|row| {
                            Some((
                                row["id"].as_u64()?,
                                row["name"].as_str().unwrap_or("").to_owned(),
                            ))
                        })
                        .collect();
                    self.enemy_id = None;
                }
                Err(error) => *status = error,
            }
        }
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("敵ID・素材名"));
        let matches = self
            .catalog
            .iter()
            .filter(|(id, name)| format!("{id} {name}").contains(&self.search))
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt("quest-enemy-catalog")
            .max_height(130.0)
            .show_rows(ui, 20.0, matches.len(), |ui, range| {
                for (id, name) in &matches[range] {
                    ui.selectable_value(&mut self.enemy_id, Some(*id), format!("{id} {name}"));
                }
            });
    }

    fn place(
        &mut self,
        document: &mut Value,
        wave: &str,
        mode: &str,
        id: u64,
    ) -> Result<(), String> {
        let placement = &mut document[wave]["placement"];
        if mode == "fixed" {
            let slots = placement["slots"]
                .as_object_mut()
                .ok_or("Invalid fixed slots")?;
            if let Some(enemy) = slots.get_mut(&self.selected) {
                enemy
                    .as_object_mut()
                    .ok_or("Invalid enemy placement")?
                    .insert("id".into(), json!(id));
            } else {
                slots.insert(
                    self.selected.clone(),
                    json!({"id":id,"multi":[],"drop":{},"bosstype":0}),
                );
            }
        } else {
            let candidates = placement["candidates"]
                .as_array_mut()
                .ok_or("Invalid auto candidates")?;
            if let Some(enemy) = self
                .selected
                .parse::<usize>()
                .ok()
                .and_then(|index| candidates.get_mut(index))
            {
                enemy
                    .as_object_mut()
                    .ok_or("Invalid enemy placement")?
                    .insert("id".into(), json!(id));
            } else {
                self.selected = candidates.len().to_string();
                candidates.push(json!({"id":id,"drop":{},"bosstype":0}));
            }
        }
        if document.get("enemy_status").is_none() {
            document["enemy_status"] = json!({});
        }
        document["enemy_status"]
            .as_object_mut()
            .ok_or("Invalid enemy_status")?
            .entry(id.to_string())
            .or_insert_with(|| json!({"animationeffect":0}));
        Ok(())
    }

    fn show_drops(&mut self, ui: &mut egui::Ui, enemy: &mut Value, status: &mut String) -> bool {
        let mut changed = false;
        ui.collapsing("Drop候補", |ui| {
            if let Some(drop) = enemy.get_mut("drop") {
                changed |= crate::json_editor::show(ui, drop, ui.id().with("quest-drop"));
                ui.add(
                    egui::TextEdit::multiline(&mut self.tsv)
                        .hint_text("Item ID / 重み / 個数（TSV）")
                        .desired_rows(3),
                );
                ui.checkbox(&mut self.replace_drops, "現在のDropを置き換える");
                if ui.button("TSV貼付").clicked() {
                    match quest::editor_drop_tsv(&self.tsv) {
                        Ok(value) => {
                            if self.replace_drops {
                                *drop = value;
                            } else if let (Some(existing), Some(incoming)) =
                                (drop.as_object_mut(), value.as_object())
                            {
                                existing.extend(incoming.clone());
                            }
                            changed = true;
                        }
                        Err(error) => *status = error,
                    }
                }
            }
        });
        changed
    }

    fn edit_enemy(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Value,
        wave: &str,
        mode: &str,
        status: &mut String,
    ) -> bool {
        let occupied = quest::occupied_slots(&document[wave]);
        let placement = &mut document[wave]["placement"];
        let enemy = if mode == "fixed" {
            placement["slots"].get_mut(&self.selected)
        } else {
            self.selected
                .parse::<usize>()
                .ok()
                .and_then(|index| placement["candidates"].get_mut(index))
        };
        let Some(enemy) = enemy else {
            return false;
        };
        let id = enemy["id"].as_u64();
        let mut changed = false;
        ui.label(format!("Enemy {}", enemy["id"]));
        if let Some(mut boss) = enemy["bosstype"].as_u64() {
            ui.horizontal(|ui| {
                ui.label("bosstype");
                if ui
                    .add(egui::DragValue::new(&mut boss).range(0..=3))
                    .changed()
                {
                    enemy["bosstype"] = json!(boss);
                    changed = true;
                }
            });
        }
        if mode == "fixed"
            && let Some(multi) = enemy["multi"].as_array_mut()
        {
            ui.horizontal_wrapped(|ui| {
                ui.label("追加占有マス");
                for slot in 1..=9 {
                    let mut enabled = multi.contains(&json!(slot));
                    let free = occupied
                        .get(&slot)
                        .is_none_or(|owner| owner == &self.selected)
                        && self.selected != slot.to_string();
                    if ui
                        .add_enabled(free, egui::Checkbox::new(&mut enabled, slot.to_string()))
                        .changed()
                    {
                        if enabled {
                            multi.push(json!(slot));
                            multi.sort_by_key(|value| value.as_u64());
                        } else {
                            multi.retain(|value| value != &json!(slot));
                        }
                        changed = true;
                    }
                }
            });
        }
        changed |= self.show_drops(ui, enemy, status);
        if ui.button("配置から削除").clicked()
            && rfd::MessageDialog::new()
                .set_title("敵を削除")
                .set_description("選択した敵をWaveから削除します。")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
        {
            if mode == "fixed" {
                placement["slots"]
                    .as_object_mut()
                    .unwrap()
                    .shift_remove(&self.selected);
            } else if let Ok(index) = self.selected.parse::<usize>() {
                placement["candidates"]
                    .as_array_mut()
                    .unwrap()
                    .remove(index);
            }
            self.selected.clear();
            return true;
        }
        if let Some(id) = id
            && let Some(value) = document["enemy_status"].get_mut(id.to_string())
        {
            ui.collapsing("敵ステータス", |ui| {
                changed |= crate::json_editor::show(ui, value, ui.id().with("enemy-status"));
            });
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_and_auto_placement_preserve_shared_enemy_status() {
        let mut editor = PlacementEditor {
            selected: "3".into(),
            ..Default::default()
        };
        let mut document = json!({"wave1":quest::empty_wave("fixed").unwrap(),"wave2":quest::empty_wave("auto").unwrap(),"enemy_status":{}});
        editor.place(&mut document, "wave1", "fixed", 17).unwrap();
        assert_eq!(quest::occupied_slots(&document["wave1"])[&3], "3");
        document["enemy_status"]["17"]["hp"] = json!(100);
        editor.selected.clear();
        editor.place(&mut document, "wave2", "auto", 17).unwrap();
        assert_eq!(document["wave2"]["placement"]["candidates"][0]["id"], 17);
        assert_eq!(document["enemy_status"]["17"]["hp"], 100);
    }
}
