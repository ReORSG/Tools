use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};
use tools_desktop::dictionary::{self, Preview};

#[derive(Default)]
pub struct DictionaryView {
    root: PathBuf,
    changed_only: bool,
    duplicates_only: bool,
    started: Option<std::time::Instant>,
    saving: bool,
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
        ui.heading("アセット辞書");
        ui.label("assets を走査 → 変更内容を確認 → out/dict に保存");
        if ui
            .add_enabled(
                self.pending.is_none(),
                egui::Button::new(if self.preview.is_some() {
                    "再走査"
                } else {
                    "素材を走査"
                }),
            )
            .clicked()
        {
            let (send, receive) = mpsc::channel();
            let root = root.to_owned();
            self.preview = None;
            self.started = Some(std::time::Instant::now());
            self.saving = false;
            status.clear();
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
                let label = if self.saving {
                    "照合・保存中"
                } else {
                    "素材を走査中"
                };
                let elapsed = self.started.map_or(0, |start| start.elapsed().as_secs());
                ui.label(format!("{label}… {elapsed}秒"));
            });
        } else if self.preview.is_none() {
            ui.weak("素材を走査すると、出力前にファイル数と重複数を確認できます。");
        }
        if let Some(preview) = &self.preview {
            let rows = preview.summary["extensions"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            let changes = rows.iter().filter(|r| r["state"] != "変更なし").count();
            ui.label(format!(
                "素材 {}件 ／ 辞書 {}件中 {}件に変更",
                preview.summary["files"],
                rows.len(),
                changes
            ));
            let save = ui
                .add_enabled(
                    changes > 0,
                    egui::Button::new(format!("辞書を作成・更新（{changes}件）")),
                )
                .clicked();
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.changed_only, "新規・更新のみ");
                ui.checkbox(&mut self.duplicates_only, "同名素材あり");
            });
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("dictionary-summary")
                    .striped(true)
                    .show(ui, |ui| {
                        for label in [
                            "拡張子",
                            "状態",
                            "ファイル数",
                            "名前の種類",
                            "重複名数",
                            "出力バイト数",
                            "保存先",
                        ] {
                            ui.strong(label);
                        }
                        ui.end_row();
                        let mut found = false;
                        for row in rows {
                            if self.changed_only && row["state"] == "変更なし"
                                || self.duplicates_only && row["duplicates"] == 0
                            {
                                continue;
                            }
                            found = true;
                            ui.label(row["extension"].as_str().unwrap_or_default());
                            ui.label(row["state"].as_str().unwrap_or_default());
                            for key in ["files", "names", "duplicates", "bytes"] {
                                ui.label(row[key].to_string());
                            }
                            let path = row["relative_path"].as_str().unwrap_or_default();
                            if ui.small_button("コピー").on_hover_text(path).clicked() {
                                ui.ctx().copy_text(path.to_owned());
                                *status = format!("{path} をコピーしました。");
                            }
                            ui.end_row();
                        }
                        if !found {
                            ui.weak("条件に一致する辞書がありません。");
                        }
                    });
            });
            if save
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
                self.saving = true;
                self.started = Some(std::time::Instant::now());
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
