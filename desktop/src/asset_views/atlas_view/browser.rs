use eframe::egui;
use scene_logic::asset::{AssetPath, PathUse};
use std::path::{Path, PathBuf};

const LAST_DIRECTORY: &str = "out/.development_tool_suite/viewer_directory.json";
const MAX_DIRECTORY_BYTES: usize = 4096;

#[derive(Default)]
pub(super) struct Browser {
    pub(super) root: PathBuf,
    folder: String,
    entries: Vec<(String, bool)>,
    paths: Vec<String>,
    labels: Vec<String>,
    visible: Vec<usize>,
    directories: usize,
    selection: Option<(String, Option<usize>)>,
    indexed_filter: Option<String>,
    filter: String,
    kind: usize,
    recent: Vec<String>,
    reveal: bool,
    pub(super) focus_search: bool,
    navigation: crate::list_ui::ListState,
}

impl Browser {
    fn clear_index(&mut self) {
        self.visible.clear();
        self.labels.clear();
        self.paths.clear();
        self.directories = 0;
        self.indexed_filter = None;
    }

    pub(super) fn record(&mut self, path: &str) {
        self.recent.retain(|previous| previous != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(16);
    }

    fn recent_menu(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
    ) -> Option<String> {
        let mut chosen = None;
        ui.menu_button("最近開いた素材", |ui| {
            ui.set_max_width((ui.ctx().screen_rect().width() * 0.65).clamp(180.0, 560.0));
            egui::ScrollArea::vertical()
                .max_height(340.0)
                .show(ui, |ui| {
                    for path in &self.recent {
                        let label = path.rsplit('/').next().unwrap_or(path);
                        if ui
                            .add(egui::Button::new(label).truncate())
                            .on_hover_text(path)
                            .clicked()
                        {
                            chosen = Some(path.clone());
                            ui.close_menu();
                        }
                    }
                });
        });
        let file = chosen?;
        let (folder, name) = file.rsplit_once('/')?;
        let previous = self.kind;
        self.kind = match name.rsplit('.').next() {
            Some(ext)
                if ext.eq_ignore_ascii_case("plist") || ext.eq_ignore_ascii_case("exportjson") =>
            {
                0
            }
            _ => 1,
        };
        if let Err(error) = self.navigate(root, folder.to_owned()) {
            self.kind = previous;
            *status = error;
            return None;
        }
        self.filter.clear();
        self.reveal = true;
        status.clear();
        if let Err(error) = self.remember_folder(root) {
            *status = error;
        }
        Some(file)
    }

    pub(super) fn refresh(&mut self, root: &Path) -> Result<(), String> {
        if self.root != root || self.folder.is_empty() {
            self.root = root.to_owned();
            self.folder = "assets".into();
            self.filter.clear();
            self.navigation = Default::default();
            match tools_platform::read::read_at(root, LAST_DIRECTORY, MAX_DIRECTORY_BYTES) {
                Ok(bytes) => {
                    let folder: String = serde_json::from_slice(&bytes)
                        .map_err(|error| format!("{LAST_DIRECTORY}: {error}"))?;
                    if folder == "assets"
                        || AssetPath::new(&format!("./{folder}"), PathUse::Authoring).is_ok()
                    {
                        self.folder = folder;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{LAST_DIRECTORY}: {error}")),
            }
        }
        let assets = tools_platform::path::resolve(root, "assets", false)
            .map_err(|error| error.to_string())?;
        if !assets.try_exists().map_err(|error| error.to_string())? {
            self.folder = "assets".into();
            self.entries.clear();
            self.clear_index();
            self.navigation = Default::default();
            return Ok(());
        }
        if let Err(error) = self.navigate(root, self.folder.clone()) {
            if self.folder != "assets" {
                return self.navigate(root, "assets".into());
            }
            self.entries.clear();
            self.clear_index();
            return Err(error);
        }
        Ok(())
    }

    fn navigate(&mut self, root: &Path, folder: String) -> Result<(), String> {
        let extensions: &[&str] = match self.kind {
            1 => &["png", "jpg", "jpeg"],
            2 => &["plist"],
            3 => &["exportjson"],
            _ => &["plist", "exportjson"],
        };
        let entries =
            crate::asset_browser::list_folder(root, &folder, extensions, PathUse::Authoring)?;
        self.folder = folder;
        self.entries = entries;
        self.clear_index();
        for (name, directory) in &self.entries {
            self.paths.push(format!("{}/{name}", self.folder));
            self.labels.push(if *directory {
                format!("{name}/")
            } else {
                name.clone()
            });
        }
        self.navigation = Default::default();
        Ok(())
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        selected: &str,
        status: &mut String,
    ) -> Option<String> {
        if !self.recent.is_empty()
            && let Some(file) = self.recent_menu(ui, root, status)
        {
            return Some(file);
        }
        let mut folder = crate::list_ui::folder_path(ui, &self.folder, "assets");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.folder != "assets", egui::Button::new("上へ"))
                .clicked()
            {
                folder = self
                    .folder
                    .rsplit_once('/')
                    .map(|(parent, _)| parent.to_owned());
            }
            if ui
                .add_enabled(self.folder != "assets", egui::Button::new("assets"))
                .clicked()
            {
                folder = Some("assets".into());
            }
            if ui.button("更新").clicked() {
                crate::animation_view::clear_asset_names();
                match self.refresh(root) {
                    Ok(()) => status.clear(),
                    Err(error) => *status = error,
                }
            }
        });
        let previous_kind = self.kind;
        ui.horizontal_wrapped(|ui| {
            for (index, label) in ["plist＋動作", "画像", "plist", "動作"].iter().enumerate()
            {
                ui.selectable_value(&mut self.kind, index, *label);
            }
        });
        if previous_kind != self.kind
            && let Err(error) = self.navigate(root, self.folder.clone())
        {
            self.kind = previous_kind;
            *status = error;
        }
        let search = crate::list_ui::search(
            ui,
            "atlas-search",
            &mut self.filter,
            "フォルダー・素材名を検索",
            std::mem::take(&mut self.focus_search),
            true,
        );
        if self.indexed_filter.as_ref() != Some(&self.filter) {
            let query = crate::list_ui::SearchQuery::new(&self.filter);
            self.visible.clear();
            self.directories = 0;
            for (index, (name, directory)) in self.entries.iter().enumerate() {
                if query.matches(name) {
                    self.visible.push(index);
                    self.directories += usize::from(*directory);
                }
            }
            self.indexed_filter = Some(self.filter.clone());
            self.selection = None;
        }
        let directories = self.directories;
        let entries = &self.visible;
        ui.label(format!(
            "{directories}フォルダー / {}素材",
            entries.len() - directories
        ));
        if entries.len() == directories {
            if self.filter.is_empty() {
                ui.weak("このフォルダーに表示できる素材はありません。");
            } else {
                ui.weak("検索に一致する素材はありません。");
            }
        }
        let mut jump = None;
        if self
            .selection
            .as_ref()
            .is_none_or(|(path, _)| path != selected)
        {
            self.selection = Some((
                selected.to_owned(),
                entries.iter().position(|&i| self.paths[i] == selected),
            ));
        }
        if let Some((_, Some(index))) = self.selection {
            ui.horizontal_wrapped(|ui| {
                let previous = index > directories;
                let next = index + 1 < entries.len();
                if ui
                    .add_enabled(previous, egui::Button::new("前の素材"))
                    .clicked()
                {
                    jump = entries
                        .get(index.wrapping_sub(1))
                        .map(|&i| self.paths[i].clone());
                }
                if ui
                    .add_enabled(next, egui::Button::new("次の素材"))
                    .clicked()
                {
                    jump = entries.get(index + 1).map(|&i| self.paths[i].clone());
                }
            });
        }
        let mut chosen = self.navigation.show_indexed(
            ui,
            entries.len(),
            |row| {
                let i = entries[row];
                crate::list_ui::Item {
                    key: &self.paths[i],
                    label: &self.labels[i],
                    tooltip: &self.paths[i],
                }
            },
            Some(jump.as_deref().unwrap_or(selected)),
            &search,
            crate::list_ui::Options {
                id: "atlas-directory",
                row_height: 28.0,
                max_height: None,
                select_on_move: false,
                reveal: jump.is_some() || std::mem::take(&mut self.reveal),
            },
        );
        chosen = jump.or(chosen);
        if let Some(path) = chosen.as_ref()
            && entries[..directories]
                .iter()
                .any(|&i| &self.paths[i] == path)
        {
            folder = chosen.take();
        }
        if let Some(folder) = folder {
            match self.navigate(root, folder) {
                Ok(()) => {
                    self.filter.clear();
                    if let Err(error) = self.remember_folder(root) {
                        *status = error;
                    }
                }
                Err(error) => *status = error,
            }
        }
        if chosen.is_some() {
            status.clear();
        }
        chosen
    }

    fn remember_folder(&self, root: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(&self.folder).map_err(|error| error.to_string())?;
        tools_platform::write::atomic_write(
            root,
            LAST_DIRECTORY,
            &bytes,
            tools_platform::write::WritePolicy::Recovery,
        )
        .map_err(|error| format!("{LAST_DIRECTORY}: {error}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_lists_only_the_current_directory() {
        let root =
            std::env::temp_dir().join(format!("tools-viewer-directory-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/first/deep")).unwrap();
        std::fs::create_dir_all(root.join("assets/second")).unwrap();
        for name in [
            "assets/root.ExportJson",
            "assets/first/one.plist",
            "assets/first/deep/two.ExportJson",
            "assets/second/three.plist",
            "assets/first/skip.png",
        ] {
            std::fs::write(root.join(name), []).unwrap();
        }
        let mut browser = Browser::default();
        browser.refresh(&root).unwrap();
        assert_eq!(
            browser.entries,
            [
                ("first".into(), true),
                ("second".into(), true),
                ("root.ExportJson".into(), false)
            ]
        );
        let ctx = egui::Context::default();
        let mut status = String::new();
        let screen = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(360.0, 640.0),
        ));
        let output = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &root, "", &mut status);
                });
            },
        );
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "first/" => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    events: vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        browser.show(ui, &root, "", &mut status);
                    });
                },
            );
        }
        assert_eq!(browser.folder, "assets/first");
        assert_eq!(
            browser.entries,
            [("deep".into(), true), ("one.plist".into(), false)]
        );
        let mut reopened = Browser::default();
        reopened.refresh(&root).unwrap();
        assert_eq!(reopened.folder, "assets/first");
        assert_eq!(reopened.entries, browser.entries);
        browser.navigate(&root, "assets/first/deep".into()).unwrap();
        assert_eq!(browser.entries, [("two.ExportJson".into(), false)]);
        browser.refresh(&root).unwrap();
        assert_eq!(browser.folder, "assets/first/deep");
        assert!(browser.navigate(&root, "outside".into()).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
