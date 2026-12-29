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
    filter: String,
    kind: usize,
    pub(super) focus_search: bool,
    navigation: crate::list_ui::ListState,
}

impl Browser {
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
            self.navigation = Default::default();
            return Ok(());
        }
        if let Err(error) = self.navigate(root, self.folder.clone()) {
            if self.folder != "assets" {
                return self.navigate(root, "assets".into());
            }
            self.entries.clear();
            return Err(error);
        }
        Ok(())
    }

    fn navigate(&mut self, root: &Path, folder: String) -> Result<(), String> {
        let entries = crate::asset_browser::list_folder(
            root,
            &folder,
            &["plist", "exportjson", "png", "jpg", "jpeg"],
            PathUse::Authoring,
        )?;
        self.folder = folder;
        self.entries = entries;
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
            if ui.button("更新").clicked()
                && let Err(error) = self.refresh(root)
            {
                *status = error;
            }
        });
        let previous_kind = self.kind;
        ui.horizontal_wrapped(|ui| {
            for (index, label) in ["全て", "画像", "plist", "動作"].iter().enumerate() {
                ui.selectable_value(&mut self.kind, index, *label);
            }
        });
        if previous_kind != self.kind {
            self.navigation = Default::default();
        }
        let search = crate::list_ui::search(
            ui,
            "atlas-search",
            &mut self.filter,
            "フォルダー・素材名を検索",
            std::mem::take(&mut self.focus_search),
            true,
        );
        let query = crate::list_ui::SearchQuery::new(&self.filter);
        let entries: Vec<_> = self
            .entries
            .iter()
            .filter(|(name, directory)| {
                query.matches(name)
                    && (*directory
                        || self.kind == 0
                        || self.kind
                            == match name.rsplit('.').next() {
                                Some(ext) if ext.eq_ignore_ascii_case("plist") => 2,
                                Some(ext) if ext.eq_ignore_ascii_case("exportjson") => 3,
                                _ => 1,
                            })
            })
            .collect();
        let directories = entries.iter().filter(|(_, directory)| *directory).count();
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
        let labels = entries
            .iter()
            .map(|(name, directory)| {
                if *directory {
                    format!("{name}/")
                } else {
                    name.clone()
                }
            })
            .collect::<Vec<_>>();
        let paths = entries
            .iter()
            .map(|(name, _)| format!("{}/{name}", self.folder))
            .collect::<Vec<_>>();
        let items = labels
            .iter()
            .zip(&paths)
            .map(|(label, path)| crate::list_ui::Item {
                key: path,
                label,
                tooltip: path,
            })
            .collect::<Vec<_>>();
        let mut jump = None;
        if let Some(index) = paths.iter().position(|path| path == selected) {
            ui.horizontal_wrapped(|ui| {
                let previous = index > directories;
                let next = index + 1 < paths.len();
                if ui
                    .add_enabled(previous, egui::Button::new("前の素材"))
                    .clicked()
                {
                    jump = paths.get(index.wrapping_sub(1)).cloned();
                }
                if ui
                    .add_enabled(next, egui::Button::new("次の素材"))
                    .clicked()
                {
                    jump = paths.get(index + 1).cloned();
                }
            });
        }
        let mut chosen = self.navigation.show(
            ui,
            &items,
            Some(jump.as_deref().unwrap_or(selected)),
            &search,
            crate::list_ui::Options {
                id: "atlas-directory",
                row_height: 28.0,
                max_height: None,
                select_on_move: false,
                reveal: jump.is_some(),
            },
        );
        chosen = jump.or(chosen);
        if let Some(path) = chosen.as_ref()
            && let Some(index) = paths.iter().position(|item| item == path)
            && entries[index].1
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
