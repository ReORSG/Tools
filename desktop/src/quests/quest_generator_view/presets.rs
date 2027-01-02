use super::form;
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
    feedback: Option<Result<String, String>>,
    draft: Option<CreatePreset>,
}

struct CreatePreset {
    config: Value,
    form: form::Form,
    name: String,
    error: String,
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
        .ok_or("プリセット一覧の形式が不正です。")?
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
    write::atomic_write(
        root,
        FILE,
        plan["content"]
            .as_str()
            .ok_or("プリセットの出力形式が不正です。")?
            .as_bytes(),
        write::WritePolicy::Authored {
            expected,
            overwrite: expected.is_some(),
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
        if ui.button("プリセット作成").clicked() {
            match tools_core::json::parse(config.as_bytes(), quest_presets::MAX_BYTES) {
                Ok(config) if form::editable(&config) => {
                    self.draft = Some(CreatePreset {
                        config,
                        form: form::Form::default(),
                        name: String::new(),
                        error: String::new(),
                    });
                }
                Ok(_) => *status = "生成条件の構造を確認してください。".into(),
                Err(error) => *status = error,
            }
        }
        self.show_create(ui, root);
        egui::CollapsingHeader::new("生成プリセット")
            .default_open(true)
            .show(ui, |ui| {
                let reload = ui.button("一覧を再読込").clicked();
                if (self.library.is_none() && self.feedback.is_none()) || reload {
                    match load(root) {
                        Ok(library) => {
                            self.library = Some(library);
                            self.feedback = None;
                        }
                        Err(error) => {
                            self.library = None;
                            self.feedback =
                                Some(Err(format!("プリセットを読み込めませんでした。{error}")));
                        }
                    }
                }
                self.show_controls(ui, root, config, status);
                match &self.feedback {
                    Some(Ok(message)) => {
                        ui.label(message);
                    }
                    Some(Err(error)) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    None => {}
                }
            });
    }

    fn show_create(&mut self, ui: &egui::Ui, root: &Path) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("quest-create-preset")).show(ui.ctx(), |ui| {
            let screen = ui.ctx().screen_rect();
            ui.set_width((screen.width() - 48.0).clamp(1.0, 760.0));
            ui.heading("プリセット作成");
            ui.add(egui::TextEdit::singleline(&mut draft.name).hint_text("プリセット名"));
            egui::ScrollArea::vertical()
                .max_height((screen.height() - 220.0).max(1.0))
                .show(ui, |ui| {
                    draft
                        .form
                        .show(ui, root, &mut draft.config, &mut draft.error, true);
                });
            if !draft.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &draft.error);
            }
            ui.horizontal(|ui| {
                (
                    ui.add_enabled(!draft.name.trim().is_empty(), egui::Button::new("保存"))
                        .clicked(),
                    ui.button("キャンセル").clicked(),
                )
            })
            .inner
        });
        let (submit, cancel) = modal.inner;
        if submit {
            let result = (|| {
                let library = load(root)?;
                let conditions = extract_conditions(draft.config.clone())?;
                save(
                    root,
                    &json!({
                        "action":"add", "name":draft.name.trim(),
                        "expected_sha256":library["sha256"], "conditions":conditions
                    }),
                )
            })();
            match result {
                Ok(library) => {
                    self.selected = draft.name.trim().to_owned();
                    self.name = self.selected.clone();
                    self.feedback = Some(Ok(format!("「{}」を保存しました。", self.selected)));
                    self.library = Some(library);
                    self.draft = None;
                }
                Err(error) => draft.error = format!("プリセットを保存できませんでした。{error}"),
            }
        } else if cancel || modal.should_close() {
            self.draft = None;
        }
    }

    fn show_controls(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        config: &mut String,
        status: &mut String,
    ) {
        let Some(library) = self.library.as_ref() else {
            return;
        };
        let Some(rows) = library["presets"].as_array() else {
            return;
        };
        if rows.is_empty() {
            ui.label("保存済みのプリセットはありません。");
        }
        egui::ComboBox::from_id_salt("quest-preset")
            .selected_text(if self.selected.is_empty() {
                "保存済み設定を選択"
            } else {
                &self.selected
            })
            .show_ui(ui, |ui| {
                for row in rows {
                    if let Some(name) = row["name"].as_str()
                        && ui
                            .selectable_value(&mut self.selected, name.to_owned(), name)
                            .clicked()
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
                    (
                        "敵候補と分類を適用",
                        Some(
                            &[
                                "enemy_ids",
                                "enemy_attributes",
                                "attributes",
                                "objecttype",
                                "animationeffect",
                            ][..],
                        ),
                    ),
                    (
                        "Drop条件を適用",
                        Some(
                            &[
                                "drop_rules",
                                "drop_count",
                                "item_master_path",
                                "clear_rewards",
                            ][..],
                        ),
                    ),
                ] {
                    if ui.button(label).clicked() {
                        let result = apply(config, &row["conditions"], keys);
                        match result {
                            Ok(text) => {
                                *config = text;
                                self.feedback =
                                    Some(Ok(format!("{}を適用しました。", self.selected)));
                            }
                            Err(error) => self.feedback = Some(Err(error)),
                        }
                    }
                }
            });
        }
        ui.label("現在の生成条件をプリセットとして保存");
        ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("プリセット名"));
        let name = self.name.trim();
        let duplicate = rows.iter().any(|row| row["name"] == name);
        if duplicate && name == self.selected {
            ui.label("新規保存する場合は別の名前を入力してください。");
        } else if duplicate {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "同じ名前のプリセットがあります。",
            );
        }
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !name.is_empty() && !duplicate,
                    egui::Button::new("新規保存"),
                )
                .clicked()
            {
                action = Some("add");
            }
            if ui
                .add_enabled(
                    selected.is_some() && !name.is_empty() && (!duplicate || name == self.selected),
                    egui::Button::new("選択中の設定を更新"),
                )
                .clicked()
            {
                action = Some("update");
            }
            if ui
                .add_enabled(selected.is_some(), egui::Button::new("削除"))
                .clicked()
                && rfd::MessageDialog::new()
                    .set_title("プリセット削除")
                    .set_description(&self.selected)
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                action = Some("delete");
            }
        });
        if let Some(action) = action {
            let result = (|| -> Result<Value, String> {
                let mut request = json!({"action":action,"name":if action == "add" { name } else { &self.selected },"expected_sha256":library["sha256"]});
                if action != "delete" {
                    request["conditions"] = conditions_from_config(config)?;
                    if action == "update" {
                        request["new_name"] = json!(name);
                    }
                }
                save(root, &request)
            })();
            match result {
                Ok(library) => {
                    self.library = Some(library);
                    self.selected = if action == "delete" {
                        String::new()
                    } else {
                        name.to_owned()
                    };
                    self.name = self.selected.clone();
                    self.feedback = Some(Ok(if action == "delete" {
                        "プリセットを削除しました。".into()
                    } else {
                        format!("「{}」を保存しました。", self.selected)
                    }));
                    status.clear();
                }
                Err(error) => {
                    self.feedback = Some(Err(format!("プリセットを保存できませんでした。{error}")))
                }
            }
        }
    }
}

fn conditions_from_config(config: &str) -> Result<Value, String> {
    extract_conditions(tools_core::json::parse(
        config.as_bytes(),
        quest_presets::MAX_BYTES,
    )?)
}

fn extract_conditions(mut conditions: Value) -> Result<Value, String> {
    let fields = conditions
        .as_object_mut()
        .ok_or("生成条件はJSONオブジェクトで入力してください。")?;
    fields.shift_remove("quest_count");
    fields.shift_remove("seed");
    if fields.get("enemy_ids").is_some_and(Value::is_null) {
        fields.insert("enemy_ids".into(), json!([]));
    }
    Ok(conditions)
}

fn apply(config: &str, conditions: &Value, keys: Option<&[&str]>) -> Result<String, String> {
    let mut value = if config.trim().is_empty() && keys.is_none() {
        json!({"quest_count":1,"seed":0})
    } else {
        tools_core::json::parse(config.as_bytes(), quest_presets::MAX_BYTES)?
    };
    let fields = value
        .as_object_mut()
        .ok_or("クエストの生成設定が不正です。")?;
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
            .ok_or("生成するクエストの件数が未設定です。")?;
        let seed = fields
            .get("seed")
            .cloned()
            .ok_or("乱数シードが未設定です。")?;
        value = conditions.clone();
        value["quest_count"] = count;
        value["seed"] = seed;
    }
    if value.get("clear_rewards").is_none() {
        value["clear_rewards"] = json!([]);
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
        let mut source = super::super::form::initial();
        source["enemy_ids"] = Value::Null;
        let conditions = conditions_from_config(&source.to_string()).unwrap();
        assert_eq!(conditions["enemy_ids"], json!([]));
        assert!(conditions.get("quest_count").is_none());
        assert!(conditions.get("seed").is_none());
        let request = &json!({"action":"add","name":"初期条件","conditions":conditions,"expected_sha256":null});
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
