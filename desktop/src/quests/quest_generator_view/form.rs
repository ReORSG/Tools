mod skills;
use crate::quest_view::items::{self, FieldDraft, ItemPicker};
use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct Form {
    loaded: bool,
    skills: skills::Picker,
    enemies: Vec<(u32, String, String)>,
    preview: Option<(String, Result<crate::atlas_view::AtlasView, String>)>,
    query: String,
    selected_only: bool,
    enemy_band: Option<u64>,
    index: crate::quests::enemy_filter::Index,
    picker: ItemPicker,
    reward: bool,
    drafts: BTreeMap<String, FieldDraft>,
}

pub(super) fn initial() -> Value {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u32;
    json!({"wave_count":3,"quest_count":1,"mode":"fixed","min_count":1,"max_count":3,"seed":seed,"enemy_ids":[],"slots":[1,2,3,4,5,6,7,8,9],"attributes":[0,1,2,3],"steps":{"hp":1,"attack":1,"defense":1},"ranges":{"hp":[100,200],"attack":[10,30],"defense":[5,20],"speed":[12,20],"gold":[0,20]},"skill_choices":{"skill1":[0],"skill2":[0]},"objecttype":null,"animationeffect":0,"bosstype":0,"drop_rules":[],"drop_count":[0,0],"clear_rewards":[]})
}

pub(super) fn editable(value: &Value) -> bool {
    value.is_object()
        && value.get("enemy_attributes").is_none_or(Value::is_object)
        && value.get("steps").is_none_or(Value::is_object)
        && [
            "enemy_ids",
            "slots",
            "attributes",
            "drop_rules",
            "clear_rewards",
        ]
        .into_iter()
        .all(|key| value[key].is_array())
        && value["drop_count"]
            .as_array()
            .is_some_and(|rows| rows.len() == 2)
        && value.get("skill_choices").is_none_or(|choices| {
            ["skill1", "skill2"]
                .iter()
                .all(|key| choices[*key].is_array())
        })
        && ["hp", "attack", "defense", "speed", "gold"]
            .into_iter()
            .all(|key| {
                value["ranges"][key]
                    .as_array()
                    .is_some_and(|rows| rows.len() == 2)
            })
        && value["drop_rules"].as_array().is_some_and(|rows| {
            rows.iter().all(|row| {
                row.is_object()
                    && ["probability_percent", "count"]
                        .into_iter()
                        .all(|key| row[key].as_array().is_some_and(|range| range.len() == 2))
            })
        })
        && value["clear_rewards"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
}

fn number(ui: &mut egui::Ui, value: &mut Value, min: u64, max: u64) -> bool {
    stepped_number(ui, value, min, max, 1)
}

fn stepped_number(ui: &mut egui::Ui, value: &mut Value, min: u64, max: u64, step: u32) -> bool {
    let Some(mut number) = value.as_u64() else {
        ui.label("不正な値");
        return false;
    };
    if crate::widgets::numeric_input::drag(ui, &mut number, |field| {
        field.range(min..=max).speed(f64::from(step))
    })
    .changed()
    {
        *value = json!(number);
        true
    } else {
        false
    }
}

fn select(ui: &mut egui::Ui, id: &str, value: &mut Value, labels: &[&str]) -> bool {
    let mut selected = value.as_u64();
    let previous = selected;
    let label = selected
        .and_then(|index| labels.get(index as usize))
        .copied()
        .unwrap_or("選択してください");
    egui::ComboBox::from_id_salt(id)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (index, label) in labels.iter().enumerate() {
                ui.selectable_value(&mut selected, Some(index as u64), *label);
            }
        });
    if selected != previous {
        *value = json!(selected);
        true
    } else {
        false
    }
}

const ATTRIBUTES: [&str; 4] = ["斬", "突", "打", "遠"];

fn enemy_row(ui: &mut egui::Ui, config: &mut Value, id: u32, name: &str) -> bool {
    let key = id.to_string();
    let current = config["enemy_attributes"][&key].as_u64();
    let mut attribute = current;
    let mut changed = toggle(ui, &mut config["enemy_ids"], id, &key);
    egui::ComboBox::from_id_salt(("enemy-attribute", id))
        .width(90.0)
        .selected_text(
            current
                .and_then(|n| ATTRIBUTES.get(n as usize))
                .copied()
                .unwrap_or("ランダム"),
        )
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut attribute, None, "ランダム");
            for (index, label) in ATTRIBUTES.iter().enumerate() {
                ui.selectable_value(&mut attribute, Some(index as u64), *label);
            }
        });
    if attribute != current {
        changed = true;
        if let Some(value) = attribute {
            if let Some(ids) = config["enemy_ids"].as_array_mut()
                && !ids.contains(&json!(id))
            {
                ids.push(json!(id));
            }
            config["enemy_attributes"][&key] = json!(value);
        }
    }
    if changed
        && (attribute.is_none()
            || !config["enemy_ids"]
                .as_array()
                .is_some_and(|ids| ids.contains(&json!(id))))
        && let Some(map) = config["enemy_attributes"].as_object_mut()
    {
        map.remove(&key);
    }
    ui.add(egui::Label::new(name).truncate())
        .on_hover_text(name);
    changed
}

fn toggle(ui: &mut egui::Ui, values: &mut Value, number: u32, label: &str) -> bool {
    let Some(values) = values.as_array_mut() else {
        return false;
    };
    let mut chosen = values.contains(&json!(number));
    if ui.checkbox(&mut chosen, label).changed() {
        if chosen {
            values.push(json!(number));
        } else {
            values.retain(|value| value != &json!(number));
        }
        true
    } else {
        false
    }
}

impl Form {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        config: &mut Value,
        status: &mut String,
        preset: bool,
    ) -> bool {
        let mut changed = false;
        ui.heading("基本条件");
        egui::Grid::new("generation-general")
            .num_columns(4)
            .show(ui, |ui| {
                for (index, (key, label, min, max)) in [
                    ("wave_count", "Wave数", 1, 10),
                    ("quest_count", "作成数", 1, 100),
                    ("min_count", "敵数 最小", 1, 9),
                    ("max_count", "敵数 最大", 1, 9),
                    ("seed", "乱数シード", 0, u32::MAX as u64),
                ]
                .into_iter()
                .enumerate()
                {
                    if preset && matches!(key, "quest_count" | "seed") {
                        continue;
                    }
                    ui.label(label);
                    changed |= number(ui, &mut config[key], min, max);
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        ui.horizontal(|ui| {
            ui.label("配置方式");
            for (code, label) in [("fixed", "固定配置"), ("auto", "自動配置")] {
                if ui.selectable_label(config["mode"] == code, label).clicked() {
                    config["mode"] = json!(code);
                    changed = true;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("敵分類（必須）");
            changed |= select(
                ui,
                "generation-objecttype",
                &mut config["objecttype"],
                &["通常敵 (0)", "richbox (1)", "poorbox (2)"],
            );
            ui.label("ボス分類");
            changed |= select(
                ui,
                "generation-boss",
                &mut config["bosstype"],
                &crate::quests::BOSS_LABELS,
            );
            ui.label("攻撃演出番号");
            changed |= self
                .drafts
                .entry("animationeffect".into())
                .or_default()
                .show_step(
                    ui,
                    &mut config["animationeffect"],
                    items::text,
                    |raw| tools_core::quest::editor_status_value("animationeffect", raw),
                    crate::widgets::numeric_input::Step::Unit,
                );
        });
        ui.separator();
        changed |= self.enemy_choices(ui, root, config, status);
        ui.separator();
        ui.heading("配置・属性");
        if config["mode"] == "fixed" {
            egui::Grid::new("generation-slots")
                .num_columns(3)
                .show(ui, |ui| {
                    for row in tools_core::quest::BOARD_ROWS {
                        for slot in row {
                            changed |= toggle(
                                ui,
                                &mut config["slots"],
                                u32::from(slot),
                                &slot.to_string(),
                            );
                        }
                        ui.end_row();
                    }
                });
        }
        ui.horizontal(|ui| {
            ui.label("ランダム属性の抽選候補");
            for (index, label) in ATTRIBUTES.into_iter().enumerate() {
                changed |= toggle(ui, &mut config["attributes"], index as u32, label);
            }
        });
        ui.separator();
        ui.heading("ステータスの範囲");
        egui::Grid::new("generation-ranges").show(ui, |ui| {
            for label in ["項目", "最小", "最大", "刻み幅"] {
                ui.strong(label);
            }
            ui.end_row();
            for (key, label) in [("hp", "HP"), ("attack", "攻撃"), ("defense", "防御")] {
                ui.label(label);
                let step = config["steps"][key]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(1)
                    .max(1);
                for end in 0..2 {
                    changed |= stepped_number(
                        ui,
                        &mut config["ranges"][key][end],
                        0,
                        u32::MAX as u64,
                        step,
                    );
                }
                let mut next = step;
                if crate::widgets::numeric_input::drag(ui, &mut next, |field| {
                    field.range(1..=u32::MAX)
                })
                .changed()
                {
                    config["steps"][key] = json!(next);
                    changed = true;
                }
                ui.end_row();
            }
            ui.label("速度");
            // 速度コードは小さいほど速いので、最小速度には上限コードを使う。
            for end in [1, 0] {
                changed |= select(
                    ui,
                    &format!("speed-{end}"),
                    &mut config["ranges"]["speed"][end],
                    &tools_core::quest::SPEED_LABELS,
                );
            }
            ui.label("遅い → 速い");
            ui.end_row();
            ui.label("Gold");
            for end in 0..2 {
                changed |= number(ui, &mut config["ranges"]["gold"][end], 0, u32::MAX as u64);
            }
            ui.end_row();
        });
        ui.weak("最小値から刻み幅ごとに、最大値を超えない値を抽選します。");
        if config["ranges"]["speed"][0].as_u64() > config["ranges"]["speed"][1].as_u64() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "最小速度は最大速度と同じか、より遅い速度にしてください。",
            );
        }
        changed |= self.skills.show(ui, root, config);
        changed |= self.drop_rewards(ui, root, config);
        changed
    }

    fn enemy_choices(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        config: &mut Value,
        status: &mut String,
    ) -> bool {
        ui.heading("敵候補");
        if ui.button("素材一覧を再取得").clicked() || !self.loaded {
            self.loaded = true;
            match tools_desktop::quest_generation::enemy_catalog(root) {
                Ok(value) => {
                    self.enemies = value["entries"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|row| {
                            Some((
                                u32::try_from(row["id"].as_u64()?).ok()?,
                                row["name"].as_str().unwrap_or_default().to_owned(),
                                row["path"].as_str()?.to_owned(),
                            ))
                        })
                        .collect();
                    self.index
                        .refresh(self.enemies.iter().map(|(id, _, _)| u64::from(*id)));
                }
                Err(error) => *status = error,
            }
        }
        let mut changed = false;
        let selected: std::collections::BTreeSet<u64> = config["enemy_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        if selected.is_empty() {
            self.selected_only = false;
        }
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            if selected.is_empty() {
                ui.label(format!(
                    "全素材 {}件を抽選対象にしています",
                    self.enemies.len()
                ));
            } else {
                ui.label(format!("抽選対象 {}件", selected.len()));
                reset = ui
                    .checkbox(&mut self.selected_only, "選択済みのみ")
                    .changed();
            }
            if ui
                .add_enabled(!selected.is_empty(), egui::Button::new("全選択解除"))
                .on_hover_text("属性の固定も解除し、全素材から抽選します")
                .clicked()
            {
                self.selected_only = false;
                config["enemy_ids"] = json!([]);
                config["enemy_attributes"] = json!({});
                changed = true;
            }
        });
        let band_changed = self.index.show(ui, &mut self.enemy_band);
        let search_changed = crate::list_ui::search(
            ui,
            "generation-enemy-search",
            &mut self.query,
            "敵ID・名前で検索",
            false,
            false,
        )
        .changed;
        let matches = self.index.rows(
            self.enemy_band,
            &self.query,
            self.enemies
                .iter()
                .map(|(id, name, _)| (u64::from(*id), name.as_str())),
        );
        let selected_rows;
        let entries = if self.selected_only {
            selected_rows = matches
                .iter()
                .copied()
                .filter(|&i| selected.contains(&u64::from(self.enemies[i].0)))
                .collect::<Vec<_>>();
            selected_rows.as_slice()
        } else {
            matches
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("表示 {}件", entries.len()));
            if ui
                .add_enabled(
                    !entries.is_empty() && !self.selected_only,
                    egui::Button::new("表示中を選択に追加"),
                )
                .clicked()
                && let Some(ids) = config["enemy_ids"].as_array_mut()
            {
                for &index in entries {
                    let id = &self.enemies[index].0;
                    if !selected.contains(&u64::from(*id)) {
                        ids.push(json!(id));
                        changed = true;
                    }
                }
            }
            if ui.small_button("絞り込み解除").clicked() {
                self.query.clear();
                self.enemy_band = None;
                self.selected_only = false;
                reset = true;
            }
        });
        let mut preview_path = None;
        if entries.is_empty() {
            ui.weak("条件に一致する敵素材がありません。");
        }
        let mut list = egui::ScrollArea::vertical()
            .id_salt("generation-enemy-list")
            .max_height(160.0);
        if reset || band_changed || search_changed {
            list = list.vertical_scroll_offset(0.0);
        }
        list.show_rows(ui, 25.0, entries.len(), |ui, range| {
            for &index in &entries[range] {
                let (id, name, path) = &self.enemies[index];
                ui.horizontal(|ui| {
                    if ui.small_button("画像").clicked() {
                        preview_path = Some(path.clone());
                    }
                    changed |= enemy_row(ui, config, *id, name);
                });
            }
        });
        if let Some(path) = preview_path {
            let mut viewer = crate::atlas_view::AtlasView::default();
            let result = viewer.open(root, &path).map(|()| viewer);
            self.preview = Some((path, result));
        }
        if self.preview.is_some() && ui.small_button("画像を閉じる").clicked() {
            self.preview = None;
        }
        if let Some((path, preview)) = &mut self.preview {
            crate::list_ui::path_label(ui, path);
            let error = match preview {
                Ok(viewer) => viewer.show_first_frame(ui, root).err(),
                Err(error) => Some(error.clone()),
            };
            if let Some(error) = error {
                ui.label(error);
            }
        }
        changed
    }

    fn drop_rewards(&mut self, ui: &mut egui::Ui, root: &Path, config: &mut Value) -> bool {
        let mut changed = false;
        self.picker.ensure_loaded(root);
        ui.separator();
        ui.heading("Drop設定");
        ui.horizontal_wrapped(|ui| {
            ui.label("候補明細数");
            changed |= number(ui, &mut config["drop_count"][0], 0, 2880);
            ui.label("〜");
            changed |= number(ui, &mut config["drop_count"][1], 0, 2880);
            if ui.button("Drop候補を追加").clicked() {
                self.reward = false;
                self.picker.open();
            }
        });
        if let Some(rows) = config["drop_rules"].as_array_mut() {
            let mut remove = None;
            egui::Grid::new("generation-drop-rules")
                .striped(true)
                .show(ui, |ui| {
                    for label in [
                        "Item",
                        "重み 最小",
                        "重み 最大",
                        "個数 最小",
                        "個数 最大",
                        "",
                    ] {
                        ui.strong(label);
                    }
                    ui.end_row();
                    for (index, row) in rows.iter_mut().enumerate() {
                        let id = items::text(&row["item_id"]);
                        ui.label(format!("{id}\n{}", self.picker.name(&id)));
                        for end in 0..2 {
                            changed |= self
                                .drafts
                                .entry(format!("drop/{index}/{end}"))
                                .or_default()
                                .show_step(
                                    ui,
                                    &mut row["probability_percent"][end],
                                    items::text,
                                    percent,
                                    crate::widgets::numeric_input::Step::Hundredth,
                                );
                        }
                        for end in 0..2 {
                            changed |=
                                number(ui, &mut row["count"][end], 1, tools_core::MAX_SAFE_COUNT);
                        }
                        if ui.button("削除").clicked() {
                            remove = Some(index);
                        }
                        ui.end_row();
                    }
                });
            if let Some(index) = remove {
                rows.remove(index);
                self.drafts.clear();
                changed = true;
            }
        }
        ui.separator();
        ui.heading("初回クリア報酬");
        if ui.button("報酬を追加").clicked() {
            self.reward = true;
            self.picker.open();
        }
        if let Some(rows) = config["clear_rewards"].as_array_mut() {
            let mut remove = None;
            egui::Grid::new("generation-rewards").show(ui, |ui| {
                for (index, row) in rows.iter_mut().enumerate() {
                    let id = items::text(&row["item_id"]);
                    ui.label(format!("{id} {}", self.picker.name(&id)));
                    changed |= number(ui, &mut row["count"], 1, tools_core::MAX_SAFE_COUNT);
                    if ui.button("削除").clicked() {
                        remove = Some(index);
                    }
                    ui.end_row();
                }
            });
            if let Some(index) = remove {
                rows.remove(index);
                changed = true;
            }
        }
        if let Some(id) = self.picker.show(ui, root)
            && let Ok(id) = id.parse::<u32>()
        {
            if self.reward {
                if let Some(rows) = config["clear_rewards"].as_array_mut() {
                    rows.push(json!({"item_id":id,"count":1}));
                    changed = true;
                }
            } else if let Some(rows) = config["drop_rules"].as_array_mut()
                && rows.len() < 32
                && !rows.iter().any(|row| row["item_id"] == id)
            {
                rows.push(json!({"item_id":id,"probability_percent":[50,50],"count":[1,1]}));
                changed = true;
            }
        }
        changed
    }
}

fn percent(raw: &str) -> Result<Value, String> {
    let parsed = tools_core::decimal::Decimal::parse(raw)?;
    let ticks = parsed
        .clone()
        .shift(2)?
        .plain()?
        .parse::<u32>()
        .map_err(|_| "重みは0.01%単位です。")?;
    if ticks > 10000 {
        return Err("重みは0～100です。".into());
    }
    Ok(Value::Number(parsed.number()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_form_uses_the_existing_generation_contract() {
        let mut config = initial();
        assert!(editable(&config));
        assert!(config["objecttype"].is_null());
        config["objecttype"] = json!(0);
        tools_core::quest_random::validate_conditions(&config, false).unwrap();
        assert_eq!(percent("12.34").unwrap().to_string(), "12.34");
        assert!(percent("12.345").is_err());
        assert!(percent("100.01").is_err());
    }
}
