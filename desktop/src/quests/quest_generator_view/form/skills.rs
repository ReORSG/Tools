use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
use tools_core::{masters, tool_catalog};

#[derive(Default)]
pub(super) struct Picker {
    catalog: Option<Result<BTreeMap<u32, String>, String>>,
    query: String,
    filtered: Option<Vec<(u32, String)>>,
}

fn load(root: &Path) -> Result<BTreeMap<u32, String>, String> {
    let file = tool_catalog::default_master_path("skill")?;
    let raw = tools_platform::read::read_at(root, &file, tools_core::csv::MAX_BYTES)
        .map_err(|error| format!("{file} を読み込めません。{error}"))?;
    let mut catalog = BTreeMap::new();
    for row in masters::parse_csv(masters::Kind::Skill, &raw)? {
        let id = row[0]
            .trim()
            .parse::<u32>()
            .map_err(|_| "スキルIDが不正です。")?;
        if id == 0 || catalog.insert(id, row[1].clone()).is_some() {
            return Err(format!("スキルID {id} が不正または重複しています。"));
        }
    }
    Ok(catalog)
}

impl Picker {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, root: &Path, config: &mut Value) -> bool {
        ui.separator();
        ui.heading("スキル候補");
        let mut changed = false;
        if config.get("skill_choices").is_none() {
            ui.label("範囲指定を解除し、Skill1とUFの候補を選び直してください。");
            if !ui.button("候補選択に切り替える").clicked() {
                return false;
            }
            if let Some(ranges) = config["ranges"].as_object_mut() {
                ranges.shift_remove("skill1");
                ranges.shift_remove("skill2");
            }
            config["skill_choices"] = json!({"skill1":[0],"skill2":[0]});
            changed = true;
        }
        if ui.button("スキルマスターを再読込").clicked() {
            self.catalog = None;
            self.filtered = None;
        }
        let catalog = self.catalog.get_or_insert_with(|| load(root));
        if let Err(error) = catalog {
            ui.colored_label(ui.visuals().error_fg_color, error.as_str());
        }
        let choices = &mut config["skill_choices"];
        ui.weak("各列から1つずつ抽選します。「なし」も抽選候補です。");
        for (key, label) in [("skill1", "Skill1"), ("skill2", "UF")] {
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                for (index, value) in choices[key].as_array().into_iter().flatten().enumerate() {
                    let text = match value.as_u64().and_then(|v| u32::try_from(v).ok()) {
                        Some(0) => "なし".into(),
                        Some(id) => format!(
                            "{id} {}",
                            catalog
                                .as_ref()
                                .ok()
                                .and_then(|map| map.get(&id))
                                .map_or("未登録", String::as_str)
                        ),
                        None => "不正なID".into(),
                    };
                    if ui.small_button(format!("{text} ×")).clicked() {
                        remove = Some(index);
                    }
                }
            });
            if let Some(index) = remove
                && let Some(ids) = choices[key].as_array_mut()
            {
                ids.remove(index);
                if ids.is_empty() {
                    ids.push(json!(0));
                }
                changed = true;
            }
        }
        changed
            | candidate_list(
                ui,
                &mut self.query,
                catalog.as_ref().ok(),
                choices,
                &mut self.filtered,
            )
    }
}

fn candidate_list(
    ui: &mut egui::Ui,
    search: &mut String,
    catalog: Option<&BTreeMap<u32, String>>,
    choices: &mut Value,
    filtered: &mut Option<Vec<(u32, String)>>,
) -> bool {
    let mut changed = false;
    let reset = ui
        .add(egui::TextEdit::singleline(search).hint_text("ID・スキル名で検索"))
        .changed();
    if reset {
        *filtered = None;
    }
    let entries = filtered.get_or_insert_with(|| {
        let query = crate::list_ui::SearchQuery::new(search);
        std::iter::once((0, "なし"))
            .chain(
                catalog
                    .into_iter()
                    .flatten()
                    .map(|(&id, name)| (id, name.as_str())),
            )
            .map(|(id, name)| (id, format!("{id} {name}")))
            .filter(|(_, label)| query.matches(label))
            .collect()
    });
    let mut list = egui::ScrollArea::vertical()
        .id_salt("skill-candidates")
        .max_height(155.0);
    if reset {
        list = list.vertical_scroll_offset(0.0);
    }
    list.show_rows(ui, 24.0, entries.len(), |ui, range| {
        for &(id, ref label) in &entries[range] {
            ui.push_id(id, |ui| {
                ui.horizontal(|ui| {
                    for (key, label) in [("skill1", "Skill1"), ("skill2", "UF")] {
                        if super::toggle(ui, &mut choices[key], id, label) {
                            if let Some(ids) = choices[key].as_array_mut() {
                                if id != 0 && ids.len() == 2 && ids[0] == 0 {
                                    ids.remove(0);
                                }
                                if ids.is_empty() {
                                    ids.push(json!(0));
                                }
                            }
                            changed = true;
                        }
                    }
                    crate::list_ui::path_label(ui, label);
                })
            });
        }
    });
    changed
}
