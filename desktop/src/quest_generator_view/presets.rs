use eframe::egui;
use serde_json::{Value, json};
use std::path::Path;
use tools_core::quest_presets;
use tools_platform::{path, read, write};

const FILE: &str = "out/.development_tool_suite/quest_random_presets.json";

#[derive(Default)]
pub(super) struct Presets {
    library: Option<Value>,
    selected: String,
    name: String,
}

fn content(root: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = path::resolve(root, FILE, false).map_err(|error| error.to_string())?;
    if !file.exists() {
        return Ok(None);
    }
    read::read_at(root, FILE, quest_presets::MAX_BYTES)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn validate_paths(root: &Path, library: &Value) -> Result<(), String> {
    for row in library["presets"]
        .as_array()
        .ok_or("Invalid preset library")?
    {
        let conditions = &row["conditions"];
        let path = conditions["item_master_path"]
            .as_str()
            .filter(|path| !path.is_empty())
            .or_else(|| {
                (conditions["drop_rules"]
                    .as_array()
                    .is_some_and(|rules| !rules.is_empty())
                    || conditions["clear_rewards"]
                        .as_array()
                        .is_some_and(|rewards| !rewards.is_empty()))
                .then_some(tools_core::tool_catalog::OFFLINE_ITEM_PATH)
            });
        if let Some(path) = path {
            tools_platform::path::resolve(root, path, false).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn load(root: &Path) -> Result<Value, String> {
    let raw = content(root)?;
    let result = quest_presets::load(raw.as_deref())?;
    validate_paths(root, &result)?;
    Ok(result)
}

fn save(root: &Path, request: &Value) -> Result<Value, String> {
    let raw = content(root)?;
    validate_paths(root, &quest_presets::load(raw.as_deref())?)?;
    let plan = quest_presets::change(raw.as_deref(), request)?;
    validate_paths(root, &plan)?;
    let expected = plan["expected_sha256"].as_str();
    let stamp = tools_desktop::backup_stamp()?;
    write::atomic_write(
        root,
        FILE,
        plan["content"]
            .as_str()
            .ok_or("Invalid preset output")?
            .as_bytes(),
        write::WritePolicy::Authored {
            expected,
            overwrite: expected.is_some(),
            stamp: &stamp,
        },
    )
    .map_err(|error| error.to_string())?;
    load(root)
}

impl Presets {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        config: &mut String,
        status: &mut String,
    ) {
        ui.collapsing("生成プリセット", |ui| {
            if self.library.is_none() || ui.button("再読込").clicked() {
                match load(root) {
                    Ok(library) => self.library = Some(library),
                    Err(error) => { *status = error; return; }
                }
            }
            let Some(library) = self.library.as_ref() else { return; };
            let Some(rows) = library["presets"].as_array() else { return; };
            egui::ComboBox::from_id_salt("quest-preset")
                .selected_text(&self.selected)
                .show_ui(ui, |ui| {
                    for row in rows {
                        if let Some(name) = row["name"].as_str()
                            && ui.selectable_value(&mut self.selected, name.to_owned(), name).clicked()
                        {
                            self.name = name.to_owned();
                        }
                    }
                });
            let selected = rows.iter().find(|row| row["name"] == self.selected);
            if let Some(row) = selected {
                ui.horizontal_wrapped(|ui| {
                    for (label, keys) in [
                        ("全条件を適用", None),
                        ("敵IDを適用", Some(&["enemy_ids"][..])),
                        ("Drop条件を適用", Some(&["drop_rules", "drop_count", "item_master_path", "clear_rewards"][..])),
                    ] {
                        if ui.button(label).clicked() {
                            let result = apply(config, &row["conditions"], keys);
                            match result { Ok(text) => *config = text, Err(error) => *status = error }
                        }
                    }
                });
            }
            ui.text_edit_singleline(&mut self.name);
            let mut action = None;
            ui.horizontal(|ui| {
                if ui.button("新規保存").clicked() { action = Some("add"); }
                if ui.add_enabled(selected.is_some(), egui::Button::new("更新")).clicked() { action = Some("update"); }
                if ui.add_enabled(selected.is_some(), egui::Button::new("削除")).clicked()
                    && rfd::MessageDialog::new().set_title("プリセット削除").set_description(&self.selected)
                        .set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes {
                    action = Some("delete");
                }
            });
            if let Some(action) = action {
                let result = (|| -> Result<Value, String> {
                    let mut request = json!({"action":action,"name":if action == "add" { &self.name } else { &self.selected },"expected_sha256":library["sha256"]});
                    if action != "delete" {
                        let mut conditions = tools_core::json::parse(config.as_bytes(), quest_presets::MAX_BYTES)?;
                        let fields = conditions.as_object_mut().ok_or("Invalid generation configuration")?;
                        fields.shift_remove("quest_count");
                        fields.shift_remove("seed");
                        request["conditions"] = conditions;
                        if action == "update" { request["new_name"] = json!(self.name); }
                    }
                    save(root, &request)
                })();
                match result {
                    Ok(library) => {
                        self.library = Some(library);
                        self.selected = if action == "delete" { String::new() } else { self.name.clone() };
                        status.clear();
                    }
                    Err(error) => *status = error,
                }
            }
        });
    }
}

fn apply(config: &str, conditions: &Value, keys: Option<&[&str]>) -> Result<String, String> {
    let mut value = if config.trim().is_empty() && keys.is_none() {
        json!({"quest_count":1,"seed":0})
    } else {
        tools_core::json::parse(config.as_bytes(), quest_presets::MAX_BYTES)?
    };
    let fields = value
        .as_object_mut()
        .ok_or("Invalid generation configuration")?;
    if let Some(keys) = keys {
        for key in keys {
            if let Some(value) = conditions.get(*key) {
                fields.insert((*key).into(), value.clone());
            } else {
                fields.shift_remove(*key);
            }
        }
    } else {
        let count = fields
            .get("quest_count")
            .cloned()
            .ok_or("Missing quest_count")?;
        let seed = fields.get("seed").cloned().ok_or("Missing seed")?;
        value = conditions.clone();
        value["quest_count"] = count;
        value["seed"] = seed;
    }
    serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_changes_use_shared_validation_and_preserve_run_values() {
        let root =
            std::env::temp_dir().join(format!("tools-native-presets-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let baseline: Value = serde_json::from_slice(include_bytes!(
            "../../../rust_core/tests/fixtures/phase2b_baseline.json"
        ))
        .unwrap();
        let request = &baseline["presets"]["request"];
        let library = save(&root, request).unwrap();
        assert_eq!(load(&root).unwrap(), library);
        assert!(save(&root, request).is_err());
        let conditions = &library["presets"][0]["conditions"];
        let result = apply(r#"{"quest_count":3,"seed":42}"#, conditions, None).unwrap();
        let config = tools_core::json::parse(result.as_bytes(), quest_presets::MAX_BYTES).unwrap();
        assert_eq!(config["quest_count"], 3);
        assert_eq!(config["seed"], 42);
        let deleted = save(&root, &json!({"action":"delete","name":library["presets"][0]["name"],"expected_sha256":library["sha256"]})).unwrap();
        assert_eq!(deleted["presets"], json!([]));
        std::fs::remove_dir_all(root).unwrap();
    }
}
