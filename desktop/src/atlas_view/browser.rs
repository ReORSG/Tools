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
    focus: Option<egui::Id>,
}

impl Browser {
    pub(super) fn refresh(&mut self, root: &Path) -> Result<(), String> {
        if self.root != root || self.folder.is_empty() {
            self.root = root.to_owned();
            self.folder = "assets".into();
            self.filter.clear();
            self.focus = None;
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
            self.focus = None;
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
            &["plist", "exportjson"],
            PathUse::Authoring,
        )?;
        self.folder = folder;
        self.entries = entries;
        self.focus = None;
        Ok(())
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        selected: &str,
        status: &mut String,
    ) -> Option<String> {
        ui.label(&self.folder);
        let mut folder = None;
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
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("このディレクトリ内を検索")
                .desired_width(f32::INFINITY),
        );
        let search = self.filter.to_lowercase();
        let entries: Vec<_> = self
            .entries
            .iter()
            .filter(|(name, _)| search.is_empty() || name.to_lowercase().contains(&search))
            .collect();
        ui.label(format!("{}件", entries.len()));
        let files: Vec<_> = entries
            .iter()
            .enumerate()
            .filter_map(|(index, (_, directory))| (!directory).then_some(index))
            .collect();
        let current = selected
            .rsplit_once('/')
            .filter(|(folder, _)| *folder == self.folder)
            .and_then(|(_, name)| files.iter().position(|index| entries[*index].0 == name));
        let navigation = self
            .focus
            .filter(|id| ui.ctx().memory(|m| m.has_focus(*id)))
            .and_then(|_| {
                let current = current?;
                let last = files.len().checked_sub(1)?;
                [
                    (egui::Key::ArrowUp, current.saturating_sub(1)),
                    (egui::Key::ArrowDown, (current + 1).min(last)),
                    (egui::Key::Home, 0),
                    (egui::Key::End, last),
                ]
                .into_iter()
                .find_map(|(key, index)| {
                    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
                        .then_some(files[index])
                })
            });
        let mut chosen = None;
        let mut list = egui::ScrollArea::vertical().id_salt("atlas-directory");
        if let Some(index) = navigation {
            list = list.vertical_scroll_offset(index as f32 * (28.0 + ui.spacing().item_spacing.y));
        }
        list.show_rows(ui, 28.0, entries.len(), |ui, range| {
            for index in range {
                let (name, directory) = entries[index];
                let path = format!("{}/{}", self.folder, name);
                let label = if *directory {
                    format!("{name}/")
                } else {
                    name.clone()
                };
                let response = ui
                    .add_sized(
                        [ui.available_width(), 28.0],
                        egui::Button::new(label)
                            .selected(path == selected)
                            .wrap_mode(egui::TextWrapMode::Truncate),
                    )
                    .on_hover_text(&path);
                if response.has_focus() {
                    ui.ctx().memory_mut(|memory| {
                        memory.set_focus_lock_filter(
                            response.id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                }
                if response.clicked() || navigation == Some(index) {
                    response.request_focus();
                    self.focus = Some(response.id);
                    if *directory {
                        folder = Some(path);
                    } else if path != selected || response.clicked() {
                        chosen = Some(path);
                    }
                }
            }
        });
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
