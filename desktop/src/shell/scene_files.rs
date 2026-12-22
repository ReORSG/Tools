use eframe::egui;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tools_desktop::{Document, scene_catalog};

#[derive(Default)]
pub struct SceneFiles {
    pub folder: Option<String>,
    folders: BTreeSet<String>,
    next_refresh: Option<Instant>,
    rename: Option<(String, String, String)>,
}

impl SceneFiles {
    pub fn refresh(&mut self, root: &std::path::Path) -> Result<Vec<String>, String> {
        self.next_refresh = Some(Instant::now() + Duration::from_secs(1));
        let listing = scene_catalog::listing(root)?;
        self.folders = listing.folders;
        if let Some(folder) = &mut self.folder {
            while !self.folders.contains(folder) {
                *folder = folder
                    .rsplit_once('/')
                    .map_or("", |(parent, _)| parent)
                    .to_owned();
            }
        }
        Ok(listing.files)
    }

    pub fn refresh_due(&self, ctx: &egui::Context) -> bool {
        let remaining = self.next_refresh.map_or(Duration::ZERO, |deadline| {
            deadline.saturating_duration_since(Instant::now())
        });
        ctx.request_repaint_after(if remaining.is_zero() {
            Duration::from_secs(1)
        } else {
            remaining
        });
        remaining.is_zero()
    }

    pub fn select_folder(&mut self, ui: &mut egui::Ui) {
        let current = self.folder.clone().unwrap_or_default();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!current.is_empty(), egui::Button::new("上へ"))
                .clicked()
            {
                self.folder = Some(
                    current
                        .rsplit_once('/')
                        .map_or("", |(parent, _)| parent)
                        .into(),
                );
            }
        });
        if let Some(folder) = crate::list_ui::folder_path(ui, &format!("scene/{current}"), "scene")
        {
            self.folder = Some(
                folder
                    .strip_prefix("scene")
                    .unwrap_or_default()
                    .trim_start_matches('/')
                    .into(),
            );
        }
        egui::ScrollArea::vertical()
            .id_salt("scene-folder-list")
            .max_height(160.0)
            .show(ui, |ui| {
                for folder in &self.folders {
                    if !folder.is_empty()
                        && folder.rsplit_once('/').map_or("", |(parent, _)| parent) == current
                    {
                        let name = folder.rsplit('/').next().unwrap_or_default();
                        if crate::list_ui::navigation_row(ui, &format!("📁 {name}"), false, folder)
                            .clicked()
                        {
                            self.folder = Some(folder.clone());
                        }
                    }
                }
            });
    }

    pub fn includes(&self, file: &str) -> bool {
        scene_catalog::folder(file) == self.folder.as_deref().unwrap_or_default()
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
        status: &mut String,
    ) -> bool {
        if ui.button("名前変更・移動").clicked() {
            self.rename = Some((
                document.file.clone(),
                scene_catalog::folder(&document.file).to_owned(),
                scene_catalog::name(&document.file)
                    .unwrap_or_default()
                    .rsplit('/')
                    .next()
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
                ui.set_width((ui.ctx().screen_rect().width() - 48.0).clamp(1.0, 720.0));
                ui.heading("シーンの名前変更・移動");
                ui.label("シーン名（ファイル名と共通）");
                ui.text_edit_singleline(name);
                ui.label("フォルダー（小文字英数字・_、空欄はルート）");
                ui.add(egui::TextEdit::singleline(folder).desired_width(ui.available_width()));
                egui::ComboBox::from_id_salt("relocate-folder")
                    .width(ui.available_width().max(1.0))
                    .truncate()
                    .selected_text("既存フォルダー")
                    .show_ui(ui, |ui| {
                        for existing in &self.folders {
                            let label = if existing.is_empty() {
                                "ルート"
                            } else {
                                existing.as_str()
                            };
                            if crate::list_ui::navigation_row(
                                ui,
                                label,
                                *folder == *existing,
                                label,
                            )
                            .clicked()
                            {
                                *folder = existing.clone();
                                ui.close_menu();
                            }
                        }
                    });
                let destination = scene_catalog::destination(folder, name);
                if let Ok(file) = &destination {
                    crate::list_ui::path_label(ui, file);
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
