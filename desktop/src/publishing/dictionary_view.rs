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
    pending: Option<mpsc::Receiver<Result<Option<Preview>, String>>>,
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
                        Ok(Some(preview)) => {
                            self.preview = Some(preview);
                            status.clear();
                        }
                        Ok(None) => *status = "辞書を保存しました。".into(),
                        Err(error) => *status = error,
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    *status = "辞書の処理が停止しました。".into();
                }
            }
        }
        if ui
            .add_enabled(self.pending.is_none(), egui::Button::new("素材を走査"))
            .clicked()
        {
            let (send, receive) = mpsc::channel();
            let root = root.to_owned();
            self.preview = None;
            self.pending = Some(receive);
            std::thread::spawn(move || {
                let _ = send.send(
                    dictionary::preview(&root)
                        .map(Some)
                        .map_err(|error| format!("素材の走査に失敗しました。\n{error}")),
                );
            });
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("素材と辞書を処理しています…");
            });
        } else if self.preview.is_none() {
            ui.weak("素材を走査すると、出力前にファイル数と重複数を確認できます。");
        }
        if let Some(preview) = &self.preview {
            ui.label(format!("ファイル数: {}", preview.summary["files"]));
            if let Some(extensions) = preview.summary["extensions"].as_array() {
                egui::Grid::new("dictionary-summary").show(ui, |ui| {
                    for row in extensions {
                        ui.label(row["extension"].as_str().unwrap_or_default());
                        ui.label(format!("ファイル数: {}", row["files"]));
                        ui.label(format!("重複: {}", row["duplicates"]));
                        ui.end_row();
                    }
                });
            }
            if ui.button("辞書を作成").clicked()
                && rfd::MessageDialog::new()
                    .set_title("辞書の作成")
                    .set_description("確認した辞書を out/dict に保存しますか？")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
                && let Some(preview) = self.preview.take()
            {
                let (send, receive) = mpsc::channel();
                let root = root.to_owned();
                self.pending = Some(receive);
                *status = "辞書を保存しています…".into();
                ui.ctx().request_repaint();
                std::thread::spawn(move || {
                    let result = tools_desktop::backup_stamp()
                        .and_then(|stamp| dictionary::generate(&root, &preview, &stamp))
                        .map(|()| None)
                        .map_err(|error| format!("辞書の保存に失敗しました。\n{error}"));
                    let _ = send.send(result);
                });
            }
        }
    }
}
