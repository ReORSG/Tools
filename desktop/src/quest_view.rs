mod drops;
mod placement;
use eframe::egui;
use tools_core::quest;
use tools_desktop::Document;

#[derive(Default)]
pub struct WaveEditor {
    selected: String,
    placement: placement::PlacementEditor,
    drops: drops::DropEditor,
    document: Option<(std::path::PathBuf, String)>,
}

impl WaveEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let identity = (document.root().to_owned(), document.file.clone());
        if self.document.as_ref() != Some(&identity) {
            self.placement = Default::default();
            self.drops = Default::default();
            self.selected.clear();
            self.document = Some(identity);
        }
        let Ok(mut value) = quest::parse(document.text.as_bytes()) else {
            return;
        };
        let waves = quest::editor_wave_keys(&value);
        if !waves.contains(&self.selected) {
            self.selected = waves.first().cloned().unwrap_or_default();
        }
        let index = waves.iter().position(|wave| wave == &self.selected);
        ui.horizontal_wrapped(|ui| {
            for wave in &waves {
                if ui.selectable_label(&self.selected == wave, wave).clicked() {
                    self.selected.clone_from(wave);
                }
            }
        });
        ui.horizontal(|ui| {
            for (label, action, enabled) in [
                ("Add Wave", "add", true),
                ("Duplicate", "copy", index.is_some()),
                ("Up", "up", index.is_some_and(|i| i > 0)),
                ("Down", "down", index.is_some_and(|i| i + 1 < waves.len())),
                ("Delete", "delete", index.is_some()),
            ] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    if action == "delete"
                        && rfd::MessageDialog::new()
                            .set_title("Delete Wave")
                            .set_description("Delete the selected Wave?")
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            != rfd::MessageDialogResult::Yes
                    {
                        continue;
                    }
                    match quest::editor_wave_change(&value, &self.selected, action, None) {
                        Ok(result) => match serde_json::to_string_pretty(&result["document"]) {
                            Ok(text) => {
                                document.text = text;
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
        if let Ok(current) = quest::parse(document.text.as_bytes()) {
            value = current;
        }
        let mut changed = false;
        if !self.selected.is_empty() {
            changed |= self
                .placement
                .show(ui, document.root(), &mut value, &self.selected, status);
            changed |= self.drops.show(ui, &mut value, &self.selected, status);
        }
        ui.collapsing("初回クリア報酬", |ui| {
            if let Some(rewards) = value.get_mut("clear_rewards") {
                changed |= crate::json_editor::show(ui, rewards, ui.id().with("clear-rewards"));
            } else if ui.button("報酬配列を作成").clicked() {
                value["clear_rewards"] = serde_json::json!([]);
                changed = true;
            }
        });
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
    }
}
