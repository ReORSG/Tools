use eframe::egui;
use serde_json::{Value, json};
use tools_desktop::Document;
use tools_platform::{path, read, write};

#[derive(Default)]
pub struct PresetPanel {
    key: String,
    character: String,
    new_key: String,
    note: String,
}
impl PresetPanel {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        project: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        egui::CollapsingHeader::new("モーションプリセット")
            .default_open(true)
            .show(ui, |ui| {
                let Some(bases) = project["base_presets"].as_object() else {
                    return;
                };
                if !bases.contains_key(&self.key) {
                    self.key = bases.keys().next().cloned().unwrap_or_default();
                }
                egui::ComboBox::from_id_salt("motion-preset")
                    .selected_text(&self.key)
                    .show_ui(ui, |ui| {
                        for key in bases.keys() {
                            ui.selectable_value(&mut self.key, key.clone(), key);
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("キャラクター補正ID");
                    ui.text_edit_singleline(&mut self.character);
                });
                let request = json!({"key":self.key,"character_id":self.character});
                let mut action = None;
                ui.horizontal(|ui| {
                    if ui.button("プリセットをプレビュー").clicked() {
                        action = Some(("activate_preview", request.clone(), vec![]));
                    }
                    if ui.button("プレビューを反映").clicked() {
                        action = Some(("commit_preview", json!({}), vec![]));
                    }
                });
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.new_key);
                    if ui.button("プリセットを複製").clicked() {
                        let preset = &bases[&self.key];
                        let count = 1
                            + preset["stage_ids"].as_array().map_or(0, Vec::len)
                            + preset["markers"].as_array().map_or(0, Vec::len);
                        let ids = super::motion_actors::new_ids("preset", count);
                        action = Some((
                            "add_preset",
                            json!({"key":self.new_key,"clone_from":self.key}),
                            ids,
                        ));
                    }
                });
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.note);
                    if ui.button("プリセットを承認").clicked()
                        && rfd::MessageDialog::new()
                            .set_title("プリセットを承認")
                            .set_description("Confirm adoption of the current motion settings?")
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes
                    {
                        action = Some((
                            "approve_library",
                            json!({"key":self.key,"character_id":self.character,"note":self.note}),
                            vec![],
                        ));
                    }
                });
                if let Some((operation, input, ids)) = action {
                    match tools_core::motion_edit::edit(project, operation, &input, ids) {
                        Ok(next) => {
                            *project = next;
                            changed = true;
                            status.clear();
                        }
                        Err(error) => *status = error,
                    }
                }
                if ui.button("承認済みタイミングを出力").clicked() {
                    *status = export(doc.root(), project).unwrap_or_else(|e| e);
                }
            });
        changed
    }
}
fn export(root: &std::path::Path, project: &Value) -> Result<String, String> {
    let value = tools_core::motion_edit::export_library(project)?;
    let bytes = serde_json::to_vec(&value).map_err(|e| e.to_string())?;
    let file = "out/battle_motion_timing.json";
    let expected = if path::resolve(root, file, false)
        .map_err(|e| e.to_string())?
        .exists()
    {
        Some(read::hash_at(root, file).map_err(|e| e.to_string())?)
    } else {
        None
    };
    if expected.is_some()
        && rfd::MessageDialog::new()
            .set_title("Overwrite motion library")
            .set_description("Replace the existing output? A backup will be retained.")
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            != rfd::MessageDialogResult::Yes
    {
        return Ok("Export canceled".into());
    }
    let stamp = tools_desktop::backup_stamp()?;
    write::atomic_write(
        root,
        file,
        &bytes,
        write::WritePolicy::Authored {
            expected: expected.as_deref(),
            overwrite: expected.is_some(),
            stamp: &stamp,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(file.into())
}
