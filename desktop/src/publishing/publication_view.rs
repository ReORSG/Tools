use eframe::egui;
use std::{path::Path, sync::mpsc, time::Duration};
use tools_core::public_data::Options;

pub struct PublicationPanel {
    options: Options,
    pending: Option<mpsc::Receiver<Result<usize, String>>>,
    filename: String,
}

impl Default for PublicationPanel {
    fn default() -> Self {
        Self {
            options: Default::default(),
            pending: None,
            filename: "game_data.zip".into(),
        }
    }
}

fn export_destination(root: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    let stem = name
        .strip_suffix(".zip")
        .ok_or("ZIP名を指定してください。")?;
    if stem.is_empty()
        || stem.len() > 80
        || !stem.as_bytes()[0].is_ascii_alphanumeric()
        || !stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("出力ファイル名は半角英数字・_・-のZIP名を指定してください。".into());
    }
    let destination = tools_platform::path::resolve(root, &format!("exports/{name}"), false)
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(
        destination
            .parent()
            .ok_or("出力先フォルダーが見つかりません。")?,
    )
    .map_err(|error| error.to_string())?;
    Ok(destination)
}

impl PublicationPanel {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: Option<&Path>,
        clean: bool,
        status: &mut String,
    ) {
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(result) => {
                    *status = result
                        .map(|count| format!("公開ZIPを作成しました（{count}件）"))
                        .unwrap_or_else(|error| error);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    *status = "公開ZIPの作成処理が停止しました。".into();
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
            }
        }
        egui::CollapsingHeader::new("出力対象")
            .default_open(true)
            .show(ui, |ui| {
                if self.pending.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("配布ファイルを検証・作成中です…");
                    });
                } else if root.is_none() {
                    ui.label("作業フォルダーを選択すると出力できます。");
                } else if !clean {
                    ui.label("編集中の内容を保存してから出力してください。");
                }
                ui.add_enabled_ui(self.pending.is_none(), |ui| {
                    ui.checkbox(&mut self.options.include_quests, "Quest・遷移辞書を含める");
                    ui.checkbox(&mut self.options.include_gacha, "常設ガチャを含める");
                    ui.checkbox(
                        &mut self.options.include_dictionaries,
                        "アセット辞書を含める",
                    );
                    ui.horizontal(|ui| {
                        ui.label("exports/");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filename)
                                .hint_text("ZIPファイル名"),
                        );
                    });
                    if ui
                        .add_enabled(root.is_some() && clean, egui::Button::new("新規ZIPへ出力"))
                        .clicked()
                        && let Some(root) = root
                    {
                        let destination = match export_destination(root, self.filename.trim()) {
                            Ok(destination) => destination,
                            Err(error) => {
                                *status = error;
                                return;
                            }
                        };
                        let root = root.to_owned();
                        let options = Options {
                            include_quests: self.options.include_quests,
                            include_gacha: self.options.include_gacha,
                            include_dictionaries: self.options.include_dictionaries,
                        };
                        let (sender, receiver) = mpsc::channel();
                        std::thread::spawn(move || {
                            let result =
                                tools_desktop::publication::export(&root, &destination, &options);
                            let _ = sender.send(result);
                        });
                        self.pending = Some(receiver);
                        *status = "公開ZIPを検証・作成中です。".into();
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                    if ui
                        .add_enabled(
                            root.is_some() && clean && self.pending.is_none(),
                            egui::Button::new("Sceneを配布用ZIPへ出力"),
                        )
                        .clicked()
                        && let Some(root) = root
                    {
                        let destination = match export_destination(root, self.filename.trim()) {
                            Ok(destination) => destination,
                            Err(error) => {
                                *status = error;
                                return;
                            }
                        };
                        let root = root.to_owned();
                        let (sender, receiver) = mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(tools_desktop::publication::export_scenes(
                                &root,
                                &destination,
                            ));
                        });
                        self.pending = Some(receiver);
                        *status = "Scene ZIPを検証・作成中です。".into();
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                });
            });
    }
}
