use super::*;
use scene_logic::{
    asset::{AssetPath, PathUse},
    edit::Kind,
};
use std::path::Path;

#[derive(Default)]
pub(super) struct MaterialPicker {
    open: bool,
    allowed: &'static [&'static str],
    folder: String,
    entries: Vec<(String, bool)>,
    search: String,
    selected: String,
    variants: Vec<String>,
    variant_search: String,
    variant: String,
    error: String,
    preview_identity: Option<(String, String)>,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: String,
    motion_preview: crate::other_views::MotionPreview,
}

pub(super) struct Choice {
    pub path: String,
    pub variant: String,
}

fn extensions(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Image | Kind::Button | Kind::Toggle => &["png", "jpg", "plist"],
        Kind::Window | Kind::Background => &["png", "jpg"],
        Kind::Animation => &["exportjson"],
        Kind::Bgm | Kind::Se => &["hca"],
    }
}

fn list_folder(root: &Path, folder: &str, allowed: &[&str]) -> Result<Vec<(String, bool)>, String> {
    let directory =
        tools_platform::path::resolve(root, folder, false).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let metadata = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid UTF-8 material name")?;
        if name.starts_with('.') || tools_platform::path::is_link(&metadata) {
            continue;
        }
        let file = format!("./{folder}/{name}");
        let usage = if allowed == ["ttf", "otf", "ttc"] {
            PathUse::Authoring
        } else {
            PathUse::Runtime
        };
        let Ok(path) = AssetPath::new(&file, usage) else {
            continue;
        };
        if metadata.is_dir() || metadata.is_file() && path.is_one_of(allowed) {
            entries.push((name, metadata.is_dir()));
        }
    }
    entries.sort_by_key(|(name, directory)| (!directory, name.to_lowercase(), name.clone()));
    Ok(entries)
}

fn variants(root: &Path, file: &str) -> Result<Vec<String>, String> {
    let path = AssetPath::new(file, PathUse::Runtime).map_err(|e| format!("{e:?}"))?;
    if !path.is_one_of(&["plist", "exportjson"]) {
        return Ok(Vec::new());
    }
    let bytes = tools_platform::read::read_at(
        root,
        &format!("assets/{}", path.relative()),
        tools_platform::read::MAX_READ,
    )
    .map_err(|e| e.to_string())?;
    if path.is_one_of(&["plist"]) {
        return scene_logic::atlas::plist_frame_geometry(
            tools_desktop::plist::parse(&bytes)?.as_ref(),
        )
        .map(|frames| frames.into_keys().collect())
        .map_err(|e| format!("{e:?}"));
    }
    let document = tools_desktop::parse_export(&bytes, tools_platform::read::MAX_READ)?;
    if document.kind() == scene_logic::export::Kind::Widget {
        return document
            .widget_actions()
            .map(|actions| actions.into_keys().map(str::to_owned).collect())
            .map_err(|e| format!("{e:?}"));
    }
    let mut names = std::collections::BTreeSet::new();
    for animation in document.raw()["animation_data"]
        .as_array()
        .ok_or("Missing animations")?
    {
        for movement in animation["mov_data"]
            .as_array()
            .ok_or("Missing movements")?
        {
            names.insert(
                movement["name"]
                    .as_str()
                    .ok_or("Missing movement name")?
                    .to_owned(),
            );
        }
    }
    Ok(names.into_iter().collect())
}

impl MaterialPicker {
    pub(super) fn active(&self) -> bool {
        self.open
    }

    pub(super) fn close(&mut self) {
        self.open = false;
    }

    pub(super) fn begin(&mut self, root: &Path, kind: Kind, current: &str) {
        self.begin_with_extensions(root, extensions(kind), current);
    }

    pub(super) fn begin_with_extensions(
        &mut self,
        root: &Path,
        allowed: &'static [&'static str],
        current: &str,
    ) {
        self.allowed = allowed;
        self.open = true;
        self.search.clear();
        self.error.clear();
        self.selected.clear();
        self.entries.clear();
        self.variants.clear();
        self.variant_search.clear();
        self.variant.clear();
        self.preview_identity = None;
        self.preview_texture = None;
        self.preview_error.clear();
        self.motion_preview = Default::default();
        let folder = current
            .strip_prefix("./")
            .and_then(|path| path.rsplit_once('/').map(|(folder, _)| folder))
            .filter(|folder| *folder == "assets" || folder.starts_with("assets/"))
            .unwrap_or_else(|| {
                if self.folder.is_empty() {
                    "assets"
                } else {
                    &self.folder
                }
            })
            .to_owned();
        self.navigate(root, folder);
        if self.entries.is_empty() && !self.error.is_empty() {
            self.navigate(root, "assets".into());
        }
    }

    fn navigate(&mut self, root: &Path, folder: String) {
        match list_folder(root, &folder, self.allowed) {
            Ok(entries) => {
                self.folder = folder;
                self.entries = entries;
                self.error.clear();
                self.search.clear();
            }
            Err(error) => self.error = error,
        }
    }

    pub(super) fn show(&mut self, ui: &egui::Ui, root: &Path) -> Option<Choice> {
        if !self.open {
            return None;
        }
        let response =
            egui::Modal::new(egui::Id::new("scene-material-picker")).show(ui.ctx(), |ui| {
                ui.heading("素材を選択");
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        ui.horizontal(|ui| {
                            ui.label(&self.folder);
                            if let Some((parent, _)) = self.folder.rsplit_once('/')
                                && ui.button("上のフォルダー").clicked()
                            {
                                self.navigate(root, parent.to_owned());
                            }
                            if ui.button("再読み込み").clicked() {
                                self.navigate(root, self.folder.clone());
                            }
                        });
                        ui.text_edit_singleline(&mut self.search);
                        let query = self.search.to_lowercase();
                        let filtered = self
                            .entries
                            .iter()
                            .filter(|(name, _)| name.to_lowercase().contains(&query))
                            .collect::<Vec<_>>();
                        let clicked = egui::ScrollArea::vertical()
                            .max_height(300.0)
                            .show_rows(ui, 28.0, filtered.len(), |ui, range| {
                                let mut clicked = None;
                                for &(name, directory) in &filtered[range] {
                                    let path = format!("./{}/{}", self.folder, name);
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 28.0],
                                            egui::Button::new(if *directory {
                                                format!("{name}/")
                                            } else {
                                                name.clone()
                                            })
                                            .selected(self.selected == path)
                                            .wrap_mode(egui::TextWrapMode::Truncate),
                                        )
                                        .clicked()
                                    {
                                        clicked = Some((name.clone(), *directory));
                                    }
                                }
                                clicked
                            })
                            .inner;
                        if let Some((name, directory)) = clicked {
                            let path = format!("{}/{}", self.folder, name);
                            if directory {
                                self.navigate(root, path);
                            } else {
                                self.selected = format!("./{path}");
                                self.variant.clear();
                                self.variants.clear();
                                self.variant_search.clear();
                                match variants(root, &self.selected) {
                                    Ok(variants) => {
                                        self.variants = variants;
                                        self.error.clear();
                                        self.variant =
                                            self.variants.first().cloned().unwrap_or_default();
                                    }
                                    Err(error) => self.error = error,
                                }
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(350.0);
                        if !self.selected.is_empty() {
                            ui.label(&self.selected);
                        }
                        if !self.variants.is_empty() {
                            ui.label(&self.variant);
                            ui.text_edit_singleline(&mut self.variant_search);
                            let query = self.variant_search.to_lowercase();
                            let variants = self
                                .variants
                                .iter()
                                .filter(|variant| variant.to_lowercase().contains(&query))
                                .collect::<Vec<_>>();
                            egui::ScrollArea::vertical()
                                .id_salt("material-variants")
                                .max_height(160.0)
                                .show_rows(ui, 22.0, variants.len(), |ui, range| {
                                    for variant in &variants[range] {
                                        ui.selectable_value(
                                            &mut self.variant,
                                            (*variant).clone(),
                                            *variant,
                                        );
                                    }
                                });
                        }
                        if !self.error.is_empty() {
                            ui.label(&self.error);
                        }
                        self.preview(ui, root);
                    });
                });
                let needs_variant = self.selected.to_ascii_lowercase().ends_with(".plist")
                    || self.selected.to_ascii_lowercase().ends_with(".exportjson");
                let valid = !self.selected.is_empty()
                    && self.error.is_empty()
                    && (!needs_variant || !self.variant.is_empty());
                ui.horizontal(|ui| {
                    (
                        ui.add_enabled(valid, egui::Button::new("選択")).clicked(),
                        ui.button("キャンセル").clicked(),
                    )
                })
                .inner
            });
        let (apply, cancel) = response.inner;
        if apply {
            self.open = false;
            return Some(Choice {
                path: self.selected.clone(),
                variant: self.variant.clone(),
            });
        }
        if cancel || response.should_close() {
            self.open = false;
        }
        None
    }

    fn preview(&mut self, ui: &mut egui::Ui, root: &Path) {
        ui.strong("素材プレビュー");
        if self.selected.is_empty() {
            ui.label("一覧から素材を選択してください。");
            return;
        }
        let Ok(path) = AssetPath::new(&self.selected, PathUse::Runtime) else {
            return;
        };
        if path.is_one_of(&["exportjson"]) {
            if !self.variant.is_empty()
                && let Err(error) = self.motion_preview.show_asset(
                    ui,
                    root,
                    serde_json::json!({"file":self.selected,"key":self.variant}),
                )
            {
                ui.label(error);
            }
            return;
        }
        if !path.is_one_of(&["png", "jpg", "plist"]) {
            return;
        }
        let identity = (self.selected.clone(), self.variant.clone());
        if self.preview_identity.as_ref() != Some(&identity) {
            self.preview_identity = Some(identity);
            self.preview_texture = None;
            self.preview_error.clear();
            let source = if path.is_one_of(&["plist"]) {
                scene_logic::asset::ImageSource::PlistSprite {
                    path,
                    sprite: &self.variant,
                    texture: None,
                }
            } else {
                scene_logic::asset::ImageSource::File { path, uv: None }
            };
            match scene::image(root, source) {
                Ok((pixels, _)) => {
                    self.preview_texture = Some(ui.ctx().load_texture(
                        "material-picker-preview",
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|n| n as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Err(error) => self.preview_error = error,
            }
        }
        if let Some(texture) = &self.preview_texture {
            let size = texture.size_vec2();
            let scale = (330.0 / size.x).min(190.0 / size.y).min(1.0);
            ui.image((texture.id(), size * scale));
            ui.label(format!("{} × {} px", size.x as u32, size.y as u32));
        } else if !self.preview_error.is_empty() {
            ui.label(&self.preview_error);
        }
    }
}

pub(super) fn source_slots(value: &Value, prefix: &str, output: &mut Vec<String>) {
    if value.get("file").is_some() || value.get("source").is_some() {
        output.push(prefix.to_owned());
    }
    for key in [
        "state",
        "idle",
        "on push",
        "off",
        "on",
        "repeat",
        "edge_layout",
        "right",
    ] {
        if let Some(child) = value.get(key) {
            source_slots(child, &format!("{prefix}/{key}"), output);
        }
    }
}

pub(super) fn replace_slot(source: &mut Value, kind: Kind, choice: &Choice) -> Result<(), String> {
    if choice.path.to_ascii_lowercase().ends_with(".plist") {
        let fields = source.as_object_mut().ok_or("Invalid source")?;
        fields.shift_remove("file");
        fields.shift_remove("uv");
        fields.insert(
            "source".into(),
            serde_json::json!({"type":"plist_sprite","plist":choice.path,"sprite":choice.variant}),
        );
    } else {
        let fields = source.as_object_mut().ok_or("Invalid source")?;
        fields.shift_remove("source");
        fields.insert("file".into(), serde_json::json!(choice.path));
        if matches!(kind, Kind::Image | Kind::Button | Kind::Toggle) {
            fields.insert(
                "uv".into(),
                serde_json::json!({"u0":0,"v0":0,"u1":1,"v1":1}),
            );
        }
        if kind == Kind::Animation {
            fields.insert("key".into(), serde_json::json!(choice.variant));
        }
    }
    Ok(())
}

impl SceneEditor {
    pub(super) fn replace_material(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        record: &mut Value,
        kind: Kind,
        status: &mut String,
    ) -> bool {
        let mut slots = Vec::new();
        source_slots(record, "", &mut slots);
        for slot in slots {
            let Some(source) = record.pointer(&slot) else {
                continue;
            };
            let current = source["file"]
                .as_str()
                .or_else(|| source["source"]["plist"].as_str())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                let label = if slot.is_empty() {
                    "素材を変更".to_owned()
                } else {
                    format!("{slot} の素材を変更")
                };
                if ui.button(label).clicked() {
                    self.replace_target = Some(slot.clone());
                    self.replace_picker.begin(root, kind, current);
                }
                ui.label(current);
            });
        }
        let Some(choice) = self.replace_picker.show(ui, root) else {
            return false;
        };
        let Some(target) = self.replace_target.take() else {
            return false;
        };
        let result = (|| {
            let mut next = record.clone();
            let source = next.pointer_mut(&target).ok_or("Missing material slot")?;
            replace_slot(source, kind, &choice)?;
            if kind == Kind::Animation {
                crate::animation_view::Animation::load(root, &next)?;
            } else if matches!(kind, Kind::Image | Kind::Button | Kind::Toggle) {
                let source = next.pointer(&target).ok_or("Missing material slot")?;
                let image = scene_logic::document::image_source(source, PathUse::Runtime, true)
                    .map_err(|e| format!("{e:?}"))?;
                scene::image(root, image)?;
                scene::resolve_visual(root, kind, &next, 0)?;
            } else {
                scene::resolve_visual(root, kind, &next, 0)?;
            }
            Ok::<_, String>(next)
        })();
        match result {
            Ok(next) => {
                *record = next;
                status.clear();
                true
            }
            Err(error) => {
                *status = error;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_browser_lists_empty_folders_and_filters_materials_by_kind() {
        let root =
            std::env::temp_dir().join(format!("tools-material-browser-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir_all(root.join("assets/image/empty")).unwrap();
        for name in ["a.png", "b.plist", "c.hca", "d.ExportJson", "e.ttf"] {
            std::fs::write(root.join("assets/image").join(name), []).unwrap();
        }
        assert_eq!(
            list_folder(&root, "assets/image", extensions(Kind::Image)).unwrap(),
            [
                ("empty".into(), true),
                ("a.png".into(), false),
                ("b.plist".into(), false)
            ]
        );
        assert_eq!(
            list_folder(&root, "assets/image", extensions(Kind::Animation)).unwrap(),
            [("empty".into(), true), ("d.ExportJson".into(), false)]
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
