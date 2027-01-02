use super::items::{self, FieldDraft, ItemPicker};
use super::sprite_preview::{EnemyAsset, SpritePreview};
use eframe::egui;
use serde_json::{Value, json};
use std::path::Path;
use tools_core::quest;

#[derive(Default)]
pub(super) struct PlacementEditor {
    enemy_band: Option<u64>,
    wave: String,
    selected: String,
    enemy_id: Option<u64>,
    catalog: Vec<EnemyAsset>,
    index: crate::quests::enemy_filter::Index,
    preview: SpritePreview,
    preview_candidate: bool,
    search: String,
    tsv: String,
    replace_drops: bool,
    catalog_loaded: bool,
    item_picker: ItemPicker,
    drafts: std::collections::BTreeMap<String, FieldDraft>,
}

fn status_fields(
    ui: &mut egui::Ui,
    id: u64,
    value: &mut Value,
    drafts: &mut std::collections::BTreeMap<String, FieldDraft>,
) -> bool {
    let mut changed = false;
    egui::Grid::new("quest-enemy-status")
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for (key, label, kind) in [
                ("attribute", "属性", "attribute"),
                ("hp", "HP", "number"),
                ("attack", "攻撃", "number"),
                ("defense", "防御", "number"),
                ("speed", "速度", "speed"),
                ("skill1", "Skill1", "identifier"),
                ("skill2", "UF", "identifier"),
                ("gold", "Gold（敵1体）", "gold"),
                ("objecttype", "敵分類", "objecttype"),
                ("animationeffect", "攻撃演出番号", "animationeffect"),
            ] {
                ui.label(label);
                let choices: &[&str] = match key {
                    "attribute" => &["斬", "突", "打", "遠"],
                    "speed" => &quest::SPEED_LABELS,
                    "objecttype" => &["通常敵 (0)", "richbox (1)", "poorbox (2)"],
                    _ => &[],
                };
                if !choices.is_empty() {
                    let mut current = value[key].as_u64();
                    let previous = current;
                    let label = current
                        .and_then(|index| choices.get(index as usize))
                        .copied()
                        .unwrap_or("選択してください");
                    egui::ComboBox::from_id_salt(("quest-status", key))
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for (index, label) in choices.iter().enumerate() {
                                ui.selectable_value(&mut current, Some(index as u64), *label);
                            }
                        });
                    if current != previous
                        && let Some(number) = current
                    {
                        value[key] = json!(number);
                        changed = true;
                    }
                } else {
                    let other = match key {
                        "skill1" => value["skill2"].clone(),
                        "skill2" => value["skill1"].clone(),
                        _ => Value::Null,
                    };
                    let mut field = value[key].clone();
                    let edited = drafts
                        .entry(format!("status/{id}/{key}"))
                        .or_default()
                        .show_step(
                            ui,
                            &mut field,
                            items::text,
                            |raw| {
                                let result = quest::editor_status_value(kind, raw)?;
                                if kind == "identifier"
                                    && result.as_u64().is_some_and(|number| {
                                        number != 0
                                            && (other.as_u64() == Some(number)
                                                || other
                                                    .as_str()
                                                    .and_then(|text| text.parse::<u64>().ok())
                                                    == Some(number))
                                    })
                                {
                                    return Err(
                                        "Skill1とUFに同一の非ゼロIDを指定できません。".into()
                                    );
                                }
                                Ok(result)
                            },
                            if kind == "animationeffect" {
                                crate::widgets::numeric_input::Step::Unit
                            } else {
                                crate::widgets::numeric_input::Step::Unsigned
                            },
                        );
                    if edited {
                        value[key] = field;
                        changed = true;
                    }
                }
                ui.end_row();
            }
        });
    changed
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
            self.preview_candidate = false;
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
                    .set_description("配置方法を変更すると、このウェーブの敵配置が初期化されます。変更しますか？")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                match quest::editor_wave_change(document, wave, "mode", Some(next)) {
                    Ok(result) => {
                        *document = result["document"].clone();
                        self.selected.clear();
                        self.preview_candidate = false;
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if changed {
            return true;
        }
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let width = (rect.width() * 0.45).max(180.0).min(rect.width() * 0.52);
        let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(width, rect.height()));
        let right_rect =
            egui::Rect::from_min_max(egui::pos2(left_rect.right() + 8.0, rect.top()), rect.max);
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("quest-placement-left")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("quest-placement-detail")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("placement-tools")
            .show(&mut left, |ui| {
                let panel_height = left_rect.height();
                let panel_top = ui.cursor().top();
                ui.strong("敵配置");
                if mode == "fixed" {
                    // 1マスの幅 = (配置欄の幅 − 2列分の間隔) ÷ 3。
                    let tile_width = ((ui.available_width() - 2.0 * ui.spacing().item_spacing.x)
                        / 3.0)
                        .floor()
                        .max(30.0);
                    egui::ScrollArea::horizontal()
                        .id_salt("quest-placement-scroll")
                        .show(ui, |ui| {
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
                                            .map(|owner| {
                                                format!("{slot}\n敵 {}", enemies[owner]["id"])
                                            })
                                            .unwrap_or_else(|| format!("{slot}\n空き"));
                                        if ui
                                            .add(
                                                egui::Button::new(label)
                                                    .min_size(egui::vec2(tile_width, 64.0))
                                                    .selected(self.selected == key)
                                                    .wrap_mode(egui::TextWrapMode::Extend),
                                            )
                                            .clicked()
                                        {
                                            self.selected = key;
                                            self.preview_candidate = false;
                                        }
                                        if (slot - 1).is_multiple_of(3) {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for (field, label) in
                            [("min_count", "最小出現数"), ("max_count", "最大出現数")]
                        {
                            if let Some(mut count) = document[wave]["placement"][field].as_u64() {
                                ui.label(label);
                                if crate::widgets::numeric_input::drag(ui, &mut count, |field| {
                                    field.range(1..=9)
                                })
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
                        self.preview_candidate = true;
                    }
                }
                if mode == "auto"
                    && let Some(rows) = enemies.as_object()
                {
                    egui::ScrollArea::vertical()
                        .id_salt("auto-candidates")
                        .max_height(120.0)
                        .show(ui, |ui| {
                            for (key, enemy) in rows {
                                if ui
                                    .selectable_label(
                                        self.selected == *key,
                                        format!("候補 {key}　敵ID {}", enemy["id"]),
                                    )
                                    .clicked()
                                {
                                    self.selected.clone_from(key);
                                    self.preview_candidate = false;
                                }
                            }
                        });
                }
                ui.separator();
                // Keep room for the action below the candidate list, even in a short panel.
                let remaining = panel_height - (ui.cursor().top() - panel_top);
                self.show_catalog(ui, root, status, remaining);
                let placement_selected = mode == "auto" || !self.selected.is_empty();
                let action = match self.enemy_id {
                    _ if !placement_selected => "配置先のマスを選択してください".to_owned(),
                    None => "配置する敵を選択してください".to_owned(),
                    Some(id) if enemies.get(&self.selected).is_some() => {
                        format!("敵 {} を {id} に変更", enemies[&self.selected]["id"])
                    }
                    Some(id) if mode == "fixed" => {
                        format!("マス {} に敵 {id} を配置", self.selected)
                    }
                    Some(id) => format!("敵 {id} を候補に追加"),
                };
                if ui
                    .add_enabled(
                        placement_selected && self.enemy_id.is_some(),
                        egui::Button::new(action),
                    )
                    .clicked()
                    && let Some(id) = self.enemy_id
                {
                    let mut candidate = document.clone();
                    match self.place(&mut candidate, wave, &mode, id) {
                        Ok(()) => {
                            *document = candidate;
                            changed = true;
                            self.preview_candidate = false;
                            status.clear();
                        }
                        Err(error) => *status = error,
                    }
                }
            });
        self.item_picker.ensure_loaded(root);
        changed
            | egui::ScrollArea::vertical()
                .id_salt("quest-enemy-detail")
                .show(&mut right, |ui| {
                    let placed = if changed {
                        quest::wave_enemies(&document[wave])[&self.selected]["id"].as_u64()
                    } else {
                        enemies[&self.selected]["id"].as_u64()
                    };
                    let candidate = self.preview_candidate.then_some(self.enemy_id).flatten();
                    if let Some(id) = candidate.or(placed) {
                        let path = self
                            .catalog
                            .iter()
                            .find(|entry| entry.id == id)
                            .map(|entry| entry.path.as_str());
                        self.preview.show(ui, root, id, path, candidate.is_some());
                    }
                    self.edit_enemy(ui, root, document, wave, &mode, status)
                })
                .inner
    }

    fn show_catalog(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
        available: f32,
    ) {
        let top = ui.cursor().top();
        let reload = ui.button("敵素材一覧を更新").clicked();
        if !self.catalog_loaded || reload {
            self.catalog_loaded = true;
            match tools_desktop::quest_generation::enemy_catalog(root) {
                Ok(catalog) => {
                    self.catalog = catalog["entries"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(EnemyAsset::from_catalog)
                        .collect();
                    self.index
                        .refresh(self.catalog.iter().map(|entry| entry.id));
                    self.enemy_id = None;
                    self.preview_candidate = false;
                    self.preview = Default::default();
                }
                Err(error) => *status = error,
            }
        }
        let band_changed = self.index.show(ui, &mut self.enemy_band);
        let search_changed = crate::list_ui::search(
            ui,
            "placement-enemies",
            &mut self.search,
            "敵ID・素材名",
            false,
            false,
        )
        .changed;
        let matches = self.index.rows(
            self.enemy_band,
            &self.search,
            self.catalog
                .iter()
                .map(|entry| (entry.id, entry.name.as_str())),
        );
        if (band_changed || search_changed)
            && self
                .enemy_id
                .is_some_and(|id| !matches.iter().any(|&index| self.catalog[index].id == id))
        {
            self.enemy_id = None;
            self.preview_candidate = false;
        }
        if matches.is_empty() {
            ui.weak("条件に一致する敵素材がありません。");
        }
        let mut list = egui::ScrollArea::vertical()
            .id_salt("quest-enemy-catalog")
            .max_height((available - (ui.cursor().top() - top) - 42.0).max(90.0));
        if band_changed || search_changed {
            list = list.vertical_scroll_offset(0.0);
        }
        list.show_rows(ui, 20.0, matches.len(), |ui, range| {
            for &index in &matches[range] {
                let entry = &self.catalog[index];
                if ui
                    .selectable_value(
                        &mut self.enemy_id,
                        Some(entry.id),
                        format!("{} {}", entry.id, entry.name),
                    )
                    .clicked()
                {
                    self.preview_candidate = true;
                }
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

    fn show_drops(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        wave: &str,
        enemy: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        egui::CollapsingHeader::new("ドロップ候補")
            .default_open(true)
            .show(ui, |ui| {
                if let Some(drop) = enemy.get_mut("drop") {
                    if !drop.is_object() {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            "ドロップ候補の形式が不正です。ソース表示・編集で修正してください。",
                        );
                        return;
                    }
                    if ui.button("ドロップを追加").clicked() {
                        self.item_picker.open();
                    }
                    if let Some(id) = self.item_picker.show(ui, root) {
                        if drop.get(&id).is_some() {
                            *status = "同じItem IDが登録されています。".into();
                        } else {
                            drop[&id] = json!({"probability":0.5,"count":1});
                            changed = true;
                        }
                    }
                    let mut remove = None;
                    egui::Grid::new("quest-drop-fields")
                        .striped(true)
                        .show(ui, |ui| {
                            for label in ["Item ID・名前", "重み（×100）", "個数", ""] {
                                ui.strong(label);
                            }
                            ui.end_row();
                            if let Some(rows) = drop.as_object_mut() {
                                for (id, row) in rows {
                                    if !row.is_object() {
                                        if items::invalid_row(ui, id.clone(), true) {
                                            remove = Some(id.clone());
                                        }
                                        continue;
                                    }
                                    ui.label(format!("{id}\n{}", self.item_picker.name(id)));
                                    let key = format!("{wave}/{}/{id}", self.selected);
                                    changed |= self
                                        .drafts
                                        .entry(format!("{key}/probability"))
                                        .or_default()
                                        .show(
                                            ui,
                                            &mut row["probability"],
                                            |value| {
                                                tools_core::decimal::Decimal::from_value(value)
                                                    .and_then(|decimal| decimal.shift(2))
                                                    .and_then(|decimal| decimal.plain())
                                                    .unwrap_or_else(|_| items::text(value))
                                            },
                                            quest::editor_percent,
                                        );
                                    changed |= self
                                        .drafts
                                        .entry(format!("{key}/count"))
                                        .or_default()
                                        .show(ui, &mut row["count"], items::text, items::count);
                                    if ui.button("削除").clicked() {
                                        remove = Some(id.clone());
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                    if let Some(id) = remove {
                        drop.as_object_mut().unwrap().shift_remove(&id);
                        changed = true;
                    }
                    ui.collapsing("TSV貼付", |ui| {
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
                    });
                }
            });
        changed
    }

    fn edit_enemy(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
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
            ui.label("配置マスまたは敵候補を選択してください。");
            return false;
        };
        let id = enemy["id"].as_u64();
        let mut changed = false;
        ui.heading(format!("敵ID {}", enemy["id"]));
        if let Some(mut boss) = enemy["bosstype"].as_u64() {
            ui.horizontal(|ui| {
                ui.label("配置別ボス分類");
                let previous = boss;
                egui::ComboBox::from_id_salt("boss-type")
                    .selected_text(
                        crate::quests::BOSS_LABELS
                            .get(boss as usize)
                            .copied()
                            .unwrap_or("不正値"),
                    )
                    .show_ui(ui, |ui| {
                        for (index, label) in crate::quests::BOSS_LABELS.into_iter().enumerate() {
                            ui.selectable_value(&mut boss, index as u64, label);
                        }
                    });
                if previous != boss {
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
        changed |= self.show_drops(ui, root, wave, enemy, status);
        if ui.button("配置から削除").clicked()
            && rfd::MessageDialog::new()
                .set_title("敵を削除")
                .set_description("選択した敵をウェーブから削除しますか？")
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
            egui::CollapsingHeader::new("共通敵ステータス")
                .default_open(true)
                .show(ui, |ui| {
                    changed |= status_fields(ui, id, value, &mut self.drafts);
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
