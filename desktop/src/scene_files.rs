use eframe::egui;
use std::collections::BTreeSet;
use tools_desktop::{Document, scene_catalog};

#[derive(Default)]
pub struct SceneFiles {
    pub folder: Option<String>,
    rename: Option<(String, String, String)>,
}

impl SceneFiles {
    fn folders(files: &[String]) -> BTreeSet<String> {
        let mut folders = BTreeSet::from([String::new()]);
        for file in files {
            let mut folder = scene_catalog::folder(file);
            while !folder.is_empty() {
                folders.insert(folder.to_owned());
                folder = folder.rsplit_once('/').map_or("", |(parent, _)| parent);
            }
        }
        folders
    }

    pub fn select_folder(&mut self, ui: &mut egui::Ui, files: &[String]) {
        let mut folders = Self::folders(files);
        if let Some(folder) = &self.folder {
            folders.insert(folder.clone());
        }
        egui::ComboBox::from_id_salt("scene-folder")
            .selected_text(
                self.folder
                    .as_deref()
                    .map_or("すべてのフォルダー", |folder| {
                        if folder.is_empty() {
                            "ルート"
                        } else {
                            folder
                        }
                    }),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.folder, None, "すべてのフォルダー");
                for folder in folders {
                    ui.selectable_value(
                        &mut self.folder,
                        Some(folder.clone()),
                        if folder.is_empty() {
                            "ルート"
                        } else {
                            &folder
                        },
                    );
                }
            });
    }

    pub fn includes(&self, file: &str) -> bool {
        self.folder.as_ref().is_none_or(|folder| {
            scene_catalog::folder(file) == folder
                || (!folder.is_empty()
                    && scene_catalog::folder(file)
                        .strip_prefix(folder)
                        .is_some_and(|tail| tail.starts_with('/')))
        })
    }

    pub fn new_name(&self, name: &str) -> String {
        if !name.contains('/')
            && let Some(folder) = self.folder.as_ref().filter(|folder| !folder.is_empty())
        {
            format!("{folder}/{name}")
        } else {
            name.to_owned()
        }
    }

    pub fn modal_open(&self) -> bool {
        self.rename.is_some()
    }

    pub fn rename(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        files: &[String],
        status: &mut String,
    ) -> bool {
        if ui.button("名前変更・移動").clicked() {
            self.rename = Some((
                document.file.clone(),
                scene_catalog::folder(&document.file).to_owned(),
                scene_catalog::name(&document.file)
                    .unwrap_or_default()
                    .to_owned(),
            ));
        }
        let Some((file, folder, name)) = &mut self.rename else {
            return false;
        };
        if file != &document.file {
            self.rename = None;
            return false;
        }
        let response =
            egui::Modal::new(egui::Id::new("scene-file-relocate")).show(ui.ctx(), |ui| {
                ui.heading("シーンの名前変更・移動");
                ui.label("シーン名（ファイル名と共通）");
                ui.text_edit_singleline(name);
                ui.label("フォルダー（空欄はルート、新規フォルダーも指定可能）");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(folder);
                    egui::ComboBox::from_id_salt("relocate-folder")
                        .selected_text("既存フォルダー")
                        .show_ui(ui, |ui| {
                            for existing in Self::folders(files) {
                                ui.selectable_value(
                                    folder,
                                    existing.clone(),
                                    if existing.is_empty() {
                                        "ルート"
                                    } else {
                                        &existing
                                    },
                                );
                            }
                        });
                });
                let destination = scene_catalog::destination(folder, name);
                if let Ok(file) = &destination {
                    ui.label(file);
                }
                if document.dirty() {
                    ui.label("未保存の編集内容も保存します。");
                }
                ui.horizontal(|ui| {
                    let apply = ui
                        .add_enabled(destination.is_ok(), egui::Button::new("変更して保存"))
                        .clicked();
                    (apply, ui.button("キャンセル").clicked())
                })
                .inner
            });
        if response.inner.0 {
            match tools_desktop::backup_stamp()
                .and_then(|stamp| document.relocate_scene(folder, name, &stamp))
            {
                Ok(()) => {
                    self.folder = Some(folder.clone());
                    self.rename = None;
                    *status = "シーンを保存しました。".into();
                    return true;
                }
                Err(error) => *status = error,
            }
        }
        if response.inner.1 || response.should_close() {
            self.rename = None;
        }
        false
    }
}
