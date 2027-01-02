mod drops;
pub(crate) mod items;
mod placement;
mod sprite_preview;
use eframe::egui;
use tools_core::quest;
use tools_desktop::Document;

#[derive(Default)]
pub struct WaveEditor {
    selected: String,
    placement: placement::PlacementEditor,
    drops: drops::DropEditor,
    document: Option<(std::path::PathBuf, String)>,
    section: usize,
    reward_items: items::ItemPicker,
    experience_draft: items::FieldDraft,
    reward_drafts: std::collections::BTreeMap<usize, items::FieldDraft>,
}

impl WaveEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let identity = (document.root().to_owned(), document.file.clone());
        if self.document.as_ref() != Some(&identity) {
            self.placement = Default::default();
            self.drops = Default::default();
            self.selected.clear();
            self.section = 0;
            self.reward_items = Default::default();
            self.reward_drafts.clear();
            self.experience_draft = Default::default();
            self.document = Some(identity);
        }
        let mut value = match quest::parse(document.text.as_bytes()) {
            Ok(value) => value,
            Err(error) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!(
                        "クエストを読み込めません。ソース表示・編集で修正してください。{error}"
                    ),
                );
                return;
            }
        };
        if !value.is_object() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "クエストの形式が不正です。ソース表示・編集で修正してください。",
            );
            return;
        }
        let waves = quest::editor_wave_keys(&value);
        if !waves.contains(&self.selected) {
            self.selected = waves.first().cloned().unwrap_or_default();
        }
        let index = waves.iter().position(|wave| wave == &self.selected);
        ui.horizontal_wrapped(|ui| {
            for wave in &waves {
                let placement = &value[wave]["placement"];
                let detail = match quest::wave_mode(&value[wave]) {
                    "fixed" => format!(
                        "固定 {}体",
                        placement["slots"].as_object().map_or(0, |rows| rows.len())
                    ),
                    "auto" => format!(
                        "自動 {}候補",
                        placement["candidates"].as_array().map_or(0, Vec::len)
                    ),
                    _ => "配置未設定".into(),
                };
                if ui
                    .selectable_label(&self.selected == wave, format!("{wave}・{detail}"))
                    .clicked()
                {
                    self.selected.clone_from(wave);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, action, enabled) in [
                ("Wave追加", "add", true),
                ("複製", "copy", index.is_some()),
                ("上へ", "up", index.is_some_and(|i| i > 0)),
                ("下へ", "down", index.is_some_and(|i| i + 1 < waves.len())),
                ("削除", "delete", index.is_some()),
            ] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    if action == "delete"
                        && rfd::MessageDialog::new()
                            .set_title("ウェーブの削除")
                            .set_description("選択中のウェーブを削除しますか？")
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            != rfd::MessageDialogResult::Yes
                    {
                        continue;
                    }
                    match quest::editor_wave_change(&value, &self.selected, action, None) {
                        Ok(mut result) => match serde_json::to_string_pretty(&result["document"]) {
                            Ok(text) => {
                                document.text = text;
                                value = result["document"].take();
                                self.selected =
                                    result["selected"].as_str().unwrap_or_default().to_owned();
                                status.clear();
                            }
                            Err(error) => *status = error.to_string(),
                        },
                        Err(error) => *status = error,
                    }
                }
            }
        });
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if let Some(cost) = value["ap_cost"]
                .as_u64()
                .filter(|cost| u32::try_from(*cost).is_ok())
            {
                ui.label(format!("消費AP {cost}"));
            } else if ui
                .button(format!("消費APを{}に設定", quest::DEFAULT_AP_COST))
                .clicked()
                && let Some(fields) = value.as_object_mut()
            {
                fields.insert("ap_cost".into(), serde_json::json!(quest::DEFAULT_AP_COST));
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let difficulty = quest::difficulty(&value);
            ui.label(match &difficulty {
                Ok(n) => format!("難易度 {n}"),
                Err(_) => "難易度 未算出".into(),
            });
            ui.push_id("clear_exp", |ui| {
                ui.label("クリア経験値");
                let mut field = value["clear_exp"].clone();
                if self.experience_draft.show_step(
                    ui,
                    &mut field,
                    items::text,
                    |raw| {
                        let parsed = tools_core::json::parse(raw.trim().as_bytes(), 1024)?;
                        if parsed.is_number() {
                            Ok(parsed)
                        } else {
                            Err("JSON数値を入力してください。".into())
                        }
                    },
                    crate::widgets::numeric_input::Step::Unit,
                ) {
                    value["clear_exp"] = field;
                    changed = true;
                }
            });
            if ui.button("経験値を自動計算").clicked() {
                match quest::automatic_clear_exp(&value)
                    .and_then(|exp| tools_core::json::parse(exp.to_string().as_bytes(), 64))
                {
                    Ok(exp) => {
                        value["clear_exp"] = exp;
                        self.experience_draft = Default::default();
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (index, label) in ["敵配置・ステータス", "初回クリア報酬", "Drop一括編集"]
                .into_iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.section, index, label);
            }
        });
        ui.separator();
        match self.section {
            0 if !self.selected.is_empty() => {
                changed |=
                    self.placement
                        .show(ui, document.root(), &mut value, &self.selected, status)
            }
            1 => changed |= self.rewards(ui, document.root(), &mut value),
            2 if !self.selected.is_empty() => {
                changed |= egui::ScrollArea::vertical()
                    .show(ui, |ui| {
                        self.drops.show(ui, &mut value, &self.selected, status)
                    })
                    .inner;
            }
            _ => {
                ui.label("Waveを追加してください。");
            }
        }
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
    }

    fn rewards(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        value: &mut serde_json::Value,
    ) -> bool {
        self.reward_items.ensure_loaded(root);
        let mut changed = false;
        if !value["clear_rewards"].is_array() {
            if ui.button("報酬一覧を作成").clicked() {
                value["clear_rewards"] = serde_json::json!([]);
                changed = true;
            } else {
                return false;
            }
        }
        let rewards = value["clear_rewards"].as_array_mut().unwrap();
        if ui.button("報酬を追加").clicked() {
            self.reward_items.open();
        }
        if let Some(id) = self.reward_items.show(ui, root)
            && let Ok(id) = id.parse::<u32>()
        {
            rewards.push(serde_json::json!({"item_id":id,"count":1}));
            changed = true;
        }
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("clear-rewards")
                .striped(true)
                .show(ui, |ui| {
                    for header in ["Item ID・名前", "個数", ""] {
                        ui.strong(header);
                    }
                    ui.end_row();
                    for (index, reward) in rewards.iter_mut().enumerate() {
                        if !reward.is_object() {
                            if items::invalid_row(ui, format!("報酬 #{}", index + 1), false) {
                                remove = Some(index);
                            }
                            continue;
                        }
                        let id = items::text(&reward["item_id"]);
                        ui.label(format!("{id} {}", self.reward_items.name(&id)));
                        changed |= self.reward_drafts.entry(index).or_default().show(
                            ui,
                            &mut reward["count"],
                            items::text,
                            items::count,
                        );
                        if ui.button("削除").clicked() {
                            remove = Some(index);
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some(index) = remove {
            rewards.remove(index);
            self.reward_drafts.clear();
            changed = true;
        }
        changed
    }
}
