use eframe::egui;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tools_desktop::quest_generation;

#[derive(Default)]
pub struct Generator {
    root: PathBuf,
    config: String,
    preview: Option<(String, Value)>,
}
impl Generator {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
        editable: bool,
    ) -> bool {
        if self.root != root {
            self.root = root.into();
            self.preview = None;
        }
        let mut created = false;
        ui.collapsing("Random Quest generation", |ui| {
            ui.label("Generation configuration (JSON)");
            ui.add(
                egui::TextEdit::multiline(&mut self.config)
                    .desired_rows(8)
                    .code_editor(),
            );
            if ui.button("Load configuration").clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_directory(root)
                    .pick_file()
            {
                match std::fs::read_to_string(file) {
                    Ok(text) => {
                        self.config = text;
                        self.preview = None;
                    }
                    Err(error) => *status = error.to_string(),
                }
            }
            let config = tools_core::json::parse(
                self.config.as_bytes(),
                tools_core::quest_presets::MAX_BYTES,
            );
            if ui.button("Preview generation").clicked() {
                match config
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|value| quest_generation::plan(root, value, None))
                {
                    Ok(preview) => {
                        self.preview = Some((self.config.clone(), preview));
                        status.clear();
                    }
                    Err(error) => *status = error,
                }
            }
            if let Some((input, preview)) = &self.preview {
                ui.label(format!(
                    "{} Quest files",
                    preview["paths"].as_array().map_or(0, Vec::len)
                ));
                if ui
                    .add_enabled(
                        editable && input == &self.config,
                        egui::Button::new("Create Quest files"),
                    )
                    .clicked()
                    && rfd::MessageDialog::new()
                        .set_title("Create Quest files")
                        .set_description("Create the previewed Quest batch?")
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                {
                    match config.and_then(|value| quest_generation::create(root, &value, preview)) {
                        Ok(result) => {
                            *status = format!("Created {} Quest files", result["count"]);
                            created = true;
                            self.preview = None;
                        }
                        Err(error) => *status = error,
                    }
                }
            }
        });
        created
    }
}
