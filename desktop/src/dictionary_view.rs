use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};
use tools_desktop::dictionary::{self, Preview};

#[derive(Default)]
pub struct DictionaryView {
    root: PathBuf,
    preview: Option<Preview>,
    pending: Option<mpsc::Receiver<Result<Preview, String>>>,
}
impl DictionaryView {
    pub fn show(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.root != root {
            self.root = root.into();
            self.preview = None;
            self.pending = None;
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    match result {
                        Ok(preview) => {
                            self.preview = Some(preview);
                            status.clear();
                        }
                        Err(error) => *status = error,
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    *status = "Dictionary scan stopped".into();
                }
            }
        }
        if ui
            .add_enabled(self.pending.is_none(), egui::Button::new("Scan assets"))
            .clicked()
        {
            let (send, receive) = mpsc::channel();
            let root = root.to_owned();
            self.preview = None;
            self.pending = Some(receive);
            std::thread::spawn(move || {
                let _ = send.send(dictionary::preview(&root));
            });
        }
        if self.pending.is_some() {
            ui.spinner();
        }
        if let Some(preview) = &self.preview {
            ui.label(format!("Files: {}", preview.summary["files"]));
            if let Some(extensions) = preview.summary["extensions"].as_array() {
                egui::Grid::new("dictionary-summary").show(ui, |ui| {
                    for row in extensions {
                        ui.label(row["extension"].as_str().unwrap_or_default());
                        ui.label(format!("Files: {}", row["files"]));
                        ui.label(format!("Duplicates: {}", row["duplicates"]));
                        ui.end_row();
                    }
                });
            }
            if ui.button("Generate dictionaries").clicked()
                && rfd::MessageDialog::new()
                    .set_title("Generate dictionaries")
                    .set_description("Write the displayed dictionaries to out/dict?")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                *status = tools_desktop::backup_stamp()
                    .and_then(|stamp| dictionary::generate(root, preview, &stamp))
                    .map(|_| "Dictionaries saved".into())
                    .unwrap_or_else(|e| e);
                self.preview = None;
            }
        }
    }
}
