mod form;
mod presets;
use eframe::egui;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tools_desktop::{Document, Editor, quest_generation};

#[derive(Default)]
pub struct Generator {
    root: PathBuf,
    config: String,
    preview: Option<(String, Value)>,
    presets: presets::Presets,
    generated_document: Option<Document>,
    form: form::Form,
}
impl Generator {
    pub fn take_document(&mut self) -> Option<Document> {
        self.generated_document.take()
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
        editable: bool,
    ) -> bool {
        if self.root != root {
            self.root = root.into();
            self.config.clear();
            self.preview = None;
            self.presets = Default::default();
            self.generated_document = None;
            self.form = Default::default();
        }
        if self.config.trim().is_empty() {
            self.config = serde_json::to_string_pretty(&form::initial()).unwrap_or_default();
        }
        let mut created = false;
        egui::CollapsingHeader::new("生成条件")
            .default_open(true)
            .show(ui, |ui| {
                self.presets.show(ui, root, &mut self.config, status);
                if let Ok(mut value) = tools_core::json::parse(
                    self.config.as_bytes(),
                    tools_core::quest_presets::MAX_BYTES,
                ) {
                    if form::editable(&value) {
                        if self.form.show(ui, root, &mut value, status, false) {
                            self.config = serde_json::to_string_pretty(&value)
                                .unwrap_or_else(|_| self.config.clone());
                            self.preview = None;
                        }
                    } else {
                        ui.label("生成条件の構造を確認してください。");
                    }
                }
                ui.collapsing("生成条件JSONの表示・取込", |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.config)
                            .desired_rows(5)
                            .code_editor(),
                    );
                    if ui.button("初期条件へ戻す").clicked() {
                        self.config =
                            serde_json::to_string_pretty(&form::initial()).unwrap_or_default();
                        self.preview = None;
                    }
                    if ui.button("設定ファイルを読み込む").clicked()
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
                });
                if self
                    .preview
                    .as_ref()
                    .is_some_and(|(input, _)| input != &self.config)
                {
                    self.preview = None;
                }
                let config = tools_core::json::parse(
                    self.config.as_bytes(),
                    tools_core::quest_presets::MAX_BYTES,
                );
                if ui.button("生成結果を確認").clicked() {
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
                        "クエストを{}件生成",
                        preview["paths"].as_array().map_or(0, Vec::len)
                    ));
                    if input != &self.config {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "条件が変更されています。「生成結果を確認」を押し直してください。",
                        );
                    } else if let Some(waves) = preview["waves"].as_array() {
                        ui.collapsing("1件目の敵配置・ドロップを確認", |ui| {
                            ui.label(format!(
                                "抽選対象 {}種類 ／ 登場 {}種類 ／ ドロップ {}件",
                                preview["enemy_pool_count"],
                                preview["unique_enemy_count"],
                                preview["drop_entry_count"]
                            ));
                            for wave in waves {
                                let enemies = wave["enemies"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .map(|enemy| {
                                        if let Some(slot) = enemy["slot"].as_u64() {
                                            format!("マス{slot} → {}", enemy["id"])
                                        } else {
                                            enemy["id"].to_string()
                                        }
                                    })
                                    .collect::<Vec<_>>();
                                ui.label(format!("Wave {}　{}", wave["wave"], enemies.join("、")));
                            }
                        });
                    }
                    if preview["paths"]
                        .as_array()
                        .is_some_and(|paths| paths.len() > 1)
                    {
                        ui.weak("編集画面への反映は作成数が1件の場合のみ利用できます。");
                    }
                    if let Some(paths) = preview["paths"].as_array() {
                        egui::ScrollArea::vertical()
                            .max_height(95.0)
                            .show(ui, |ui| {
                                for path in paths {
                                    if let Some(path) = path.as_str() {
                                        crate::list_ui::path_label(ui, path);
                                    }
                                }
                            });
                    }
                    if ui
                        .add_enabled(
                            editable
                                && input == &self.config
                                && preview["paths"]
                                    .as_array()
                                    .is_some_and(|paths| paths.len() == 1),
                            egui::Button::new("編集画面へ反映"),
                        )
                        .clicked()
                    {
                        let result = (|| -> Result<Document, String> {
                            let revision = preview["revision"]
                                .as_str()
                                .ok_or("プレビューの版情報が見つかりません。")?;
                            let pool = preview["pool_revision"]
                                .as_str()
                                .ok_or("候補一覧の版情報が見つかりません。")?;
                            let confirmed = quest_generation::plan(
                                root,
                                config.as_ref().map_err(Clone::clone)?,
                                Some((revision, pool)),
                            )?;
                            let file = confirmed["paths"][0]
                                .as_str()
                                .ok_or("生成したクエストの保存先が見つかりません。")?;
                            let content = confirmed["outputs"][file]
                                .as_str()
                                .ok_or("生成したクエストの内容が見つかりません。")?;
                            Document::create(root, Editor::Quest, file, content.to_owned())
                        })();
                        match result {
                            Ok(document) => {
                                self.generated_document = Some(document);
                                *status = "生成結果を編集画面へ反映しました。".into();
                            }
                            Err(error) => *status = error,
                        }
                    }
                    if ui
                        .add_enabled(
                            editable && input == &self.config,
                            egui::Button::new("新規保存"),
                        )
                        .clicked()
                        && rfd::MessageDialog::new()
                            .set_title("クエストの一括作成")
                            .set_description(
                                "プレビューに表示されているクエストをまとめて作成しますか？",
                            )
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes
                    {
                        match config
                            .and_then(|value| quest_generation::create(root, &value, preview))
                        {
                            Ok(result) => {
                                *status = format!("クエストを{}件作成しました。", result["count"]);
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
