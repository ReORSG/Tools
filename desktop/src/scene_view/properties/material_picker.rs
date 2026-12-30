use crate::scene_view::{SceneEditor, Value, egui, scene};
use scene_logic::{
    asset::{AssetPath, PathUse},
    edit::Kind,
};
use std::path::Path;

struct DirectoryResults {
    rows: Vec<(usize, Option<String>)>,
    folders: usize,
}

impl DirectoryResults {
    fn new(entries: &[(String, bool)], search: &str) -> Self {
        let query = crate::list_ui::SearchQuery::new(search);
        let mut rows = Vec::with_capacity(entries.len());
        let mut folders = 0;
        for (index, (name, directory)) in entries.iter().enumerate() {
            if query.matches(name) {
                folders += usize::from(*directory);
                rows.push((index, directory.then(|| format!("📁 {name}/"))));
            }
        }
        // list_folder returns directories first. Search results show the files first
        // and retain each group's sort order without re-sorting the entire list.
        if !query.is_empty() {
            rows.rotate_left(folders);
        }
        Self { rows, folders }
    }
}

#[derive(Default)]
pub(in crate::scene_view) struct MaterialPicker {
    open: bool,
    allowed: &'static [&'static str],
    folder: String,
    entries: Vec<(String, bool)>,
    directory_results: Option<DirectoryResults>,
    search: String,
    file_list: crate::list_ui::ListState,
    original: String,
    reveal_file: bool,
    selected: String,
    variants: Vec<String>,
    variant_search: String,
    variant_list: crate::list_ui::ListState,
    variant: String,
    error: String,
    preview_identity: Option<(String, String)>,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: String,
    motion_preview: crate::asset_views::MotionPreview,
    audio_preview: crate::scene_view::preview::audio::AudioPanel,
}

pub(in crate::scene_view) struct Choice {
    pub path: String,
    pub variant: String,
}

fn extensions(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Image | Kind::Button | Kind::Toggle | Kind::Cycle => &["png", "jpg", "plist"],
        Kind::Window | Kind::Background => &["png", "jpg"],
        Kind::Animation => &["exportjson"],
        Kind::Bgm | Kind::Se => &["hca", "wav", "mp3", "ogg"],
    }
}

fn list_folder(root: &Path, folder: &str, allowed: &[&str]) -> Result<Vec<(String, bool)>, String> {
    let usage = if allowed == ["ttf", "otf", "ttc"] {
        PathUse::Authoring
    } else {
        PathUse::Runtime
    };
    crate::asset_browser::list_folder(root, folder, allowed, usage)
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
        .ok_or("アニメーション一覧が見つかりません。")?
    {
        for movement in animation["mov_data"]
            .as_array()
            .ok_or("モーション一覧が見つかりません。")?
        {
            names.insert(
                movement["name"]
                    .as_str()
                    .ok_or("モーション名が見つかりません。")?
                    .to_owned(),
            );
        }
    }
    Ok(names.into_iter().collect())
}

impl MaterialPicker {
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.open
    }

    pub(in crate::scene_view) fn close(&mut self) {
        self.open = false;
        self.audio_preview.stop();
    }

    pub(in crate::scene_view) fn begin(&mut self, root: &Path, kind: Kind, current: &str) {
        self.begin_with_extensions(root, extensions(kind), current);
    }

    pub(in crate::scene_view) fn begin_with_extensions(
        &mut self,
        root: &Path,
        allowed: &'static [&'static str],
        current: &str,
    ) {
        self.allowed = allowed;
        self.original = current.to_owned();
        self.reveal_file = !current.is_empty();
        self.audio_preview.stop();
        self.open = true;
        self.search.clear();
        self.file_list = Default::default();
        self.error.clear();
        self.selected.clear();
        self.entries.clear();
        self.directory_results = None;
        self.variants.clear();
        self.variant_search.clear();
        self.variant_list = Default::default();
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
                self.audio_preview.stop();
                self.folder = folder;
                self.entries = entries;
                self.directory_results = None;
                self.error.clear();
                self.search.clear();
                self.file_list = Default::default();
            }
            Err(error) => self.error = error,
        }
    }

    pub(in crate::scene_view) fn begin_source_browser(
        &mut self,
        root: &Path,
        kind: Kind,
        current: &str,
        sprite: &str,
    ) {
        self.begin(root, kind, current);
        self.open = false;
        self.selected = current.to_owned();
        self.variant = sprite.to_owned();
        if current.to_ascii_lowercase().ends_with(".plist") {
            match variants(root, current) {
                Ok(names) => self.variants = names,
                Err(error) => self.error = error,
            }
        }
    }

    pub(in crate::scene_view) fn show_source_browser(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
    ) -> Option<Choice> {
        self.source_browser_folders(ui, root);
        let file = self.source_browser_files(ui, root);
        let mut changed = false;
        if let Some(file) = file.filter(|file| file != &self.selected) {
            self.selected = file;
            self.variant.clear();
            self.variants.clear();
            self.variant_search.clear();
            self.variant_list = Default::default();
            match variants(root, &self.selected) {
                Ok(names) => {
                    self.variants = names;
                    self.variant = self.variants.first().cloned().unwrap_or_default();
                    self.error.clear();
                    changed = true;
                }
                Err(error) => self.error = error,
            }
        }
        let plist = self.selected.to_ascii_lowercase().ends_with(".plist");
        if plist {
            changed |= self.source_browser_sprites(ui);
            self.preview(ui, root);
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
        }
        if changed && self.error.is_empty() && (!plist || !self.variant.is_empty()) {
            Some(Choice {
                path: self.selected.clone(),
                variant: self.variant.clone(),
            })
        } else {
            None
        }
    }

    pub(in crate::scene_view) fn source_selection_matches(&self, source: &Value) -> bool {
        if let Some(file) = source["file"].as_str() {
            return self.selected == file;
        }
        source["source"]["plist"].as_str() == Some(self.selected.as_str())
            && source["source"]["sprite"].as_str() == Some(self.variant.as_str())
    }

    fn source_browser_folders(&mut self, ui: &mut egui::Ui, root: &Path) {
        let mut folder = crate::list_ui::folder_path(ui, &self.folder, "assets");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.folder != "assets", egui::Button::new("上へ"))
                .clicked()
                && let Some((parent, _)) = self.folder.rsplit_once('/')
            {
                folder = Some(parent.to_owned());
            }
            if ui.button("assets").clicked() {
                folder = Some("assets".into());
            }
            if ui.button("更新").clicked() {
                folder = Some(self.folder.clone());
            }
            let current = if self.selected.is_empty() {
                &self.original
            } else {
                &self.selected
            };
            if let Some((parent, _)) = current
                .strip_prefix("./")
                .and_then(|file| file.rsplit_once('/'))
                && ui.button("素材の場所へ").on_hover_text(current).clicked()
            {
                folder = Some(parent.to_owned());
                self.reveal_file = true;
            }
        });
        if let Some(folder) = folder {
            self.navigate(root, folder);
        }
    }

    fn source_browser_files(&mut self, ui: &mut egui::Ui, root: &Path) -> Option<String> {
        if let Some((name, directory)) = self.browser_list(ui, 180.0) {
            let path = format!("{}/{}", self.folder, name);
            if directory {
                self.navigate(root, path);
            } else {
                return Some(format!("./{path}"));
            }
        }
        None
    }

    fn browser_list(&mut self, ui: &mut egui::Ui, height: f32) -> Option<(String, bool)> {
        let search = crate::list_ui::search(
            ui,
            "material-file-search",
            &mut self.search,
            "フォルダー・素材名で検索",
            false,
            true,
        );
        if search.changed {
            self.directory_results = None;
        }
        let entries = &self.entries;
        let results: &DirectoryResults = self
            .directory_results
            .get_or_insert_with(|| DirectoryResults::new(entries, &self.search));
        ui.label(format!(
            "{}フォルダー / {}素材",
            results.folders,
            results.rows.len() - results.folders
        ));
        let current = if self.selected.is_empty() {
            &self.original
        } else {
            &self.selected
        };
        let selected = current.strip_prefix(&format!("./{}/", self.folder));
        let result = self.file_list.show_indexed(
            ui,
            results.rows.len(),
            |index| {
                let (row, label) = &results.rows[index];
                let name = &entries[*row].0;
                crate::list_ui::Item {
                    key: name,
                    label: label.as_deref().unwrap_or(name),
                    tooltip: name,
                }
            },
            selected,
            &search,
            crate::list_ui::Options {
                id: "material-directory-entries",
                row_height: 26.0,
                max_height: Some(height),
                select_on_move: false,
                reveal: std::mem::take(&mut self.reveal_file),
            },
        )?;
        entries.iter().find(|(name, _)| *name == result).cloned()
    }

    fn source_browser_sprites(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label("スプライト");
        crate::list_ui::path_label(ui, &self.variant);
        if let Some(name) = self.variant_list(ui, 140.0) {
            changed = self.variant != name;
            self.variant = name;
        }
        changed
    }

    fn variant_list(&mut self, ui: &mut egui::Ui, height: f32) -> Option<String> {
        let search = crate::list_ui::search(
            ui,
            "material-variant-search",
            &mut self.variant_search,
            "スプライト・モーション名を検索",
            false,
            true,
        );
        let query = crate::list_ui::SearchQuery::new(&self.variant_search);
        let variants = self
            .variants
            .iter()
            .filter(|name| query.matches(name))
            .collect::<Vec<_>>();
        ui.label(format!("{}件", variants.len()));
        self.variant_list.show_indexed(
            ui,
            variants.len(),
            |index| {
                let name = variants[index];
                crate::list_ui::Item {
                    key: name,
                    label: name,
                    tooltip: name,
                }
            },
            Some(&self.variant),
            &search,
            crate::list_ui::Options {
                id: "material-variants",
                row_height: 26.0,
                max_height: Some(height),
                select_on_move: true,
                reveal: false,
            },
        )
    }

    pub(in crate::scene_view) fn show(&mut self, ui: &egui::Ui, root: &Path) -> Option<Choice> {
        if !self.open {
            return None;
        }
        let response =
            egui::Modal::new(egui::Id::new("scene-material-picker")).show(ui.ctx(), |ui| {
                let screen = ui.ctx().screen_rect();
                let width = (screen.width() - 48.0).clamp(1.0, 1000.0);
                let body_height = (screen.height() - 120.0).max(1.0);
                ui.set_width(width);
                ui.heading("素材を選択");
                egui::ScrollArea::vertical()
                    .id_salt("material-picker-body")
                    .max_height(body_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        self.source_browser_folders(ui, root);
                        if ui.available_width() >= 640.0 {
                            ui.columns(2, |columns| {
                                self.modal_file_list(&mut columns[0], root);
                                self.modal_preview(&mut columns[1], root);
                            });
                        } else {
                            self.modal_file_list(ui, root);
                            self.modal_preview(ui, root);
                        }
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
            self.close();
            return Some(Choice {
                path: self.selected.clone(),
                variant: self.variant.clone(),
            });
        }
        if cancel || response.should_close() {
            self.close();
        }
        None
    }

    fn modal_file_list(&mut self, ui: &mut egui::Ui, root: &Path) {
        if let Some((name, directory)) = self.browser_list(ui, 300.0) {
            let path = format!("{}/{}", self.folder, name);
            if directory {
                self.navigate(root, path);
            } else {
                if self.selected.strip_prefix("./") != Some(path.as_str()) {
                    self.audio_preview.stop();
                }
                self.selected = format!("./{path}");
                self.variant.clear();
                self.variants.clear();
                self.variant_search.clear();
                self.variant_list = Default::default();
                match variants(root, &self.selected) {
                    Ok(names) => {
                        self.variant = names.first().cloned().unwrap_or_default();
                        self.variants = names;
                        self.error.clear();
                    }
                    Err(error) => self.error = error,
                }
            }
        }
    }

    fn modal_preview(&mut self, ui: &mut egui::Ui, root: &Path) {
        if !self.selected.is_empty() {
            crate::list_ui::path_label(ui, &self.selected);
        }
        if !self.variants.is_empty() {
            crate::list_ui::path_label(ui, &self.variant);
            if let Some(variant) = self.variant_list(ui, 180.0) {
                self.variant = variant;
            }
        }
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
        self.preview(ui, root);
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
        if path.is_one_of(&["hca"]) {
            self.audio_preview.audition(ui, root, path.relative());
            return;
        }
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

pub(in crate::scene_view) fn source_slots(value: &Value, prefix: &str, output: &mut Vec<String>) {
    if value.get("file").is_some() || value.get("source").is_some() {
        output.push(prefix.to_owned());
    }
    if let Some(states) = value["states"].as_array() {
        for (index, state) in states.iter().enumerate() {
            source_slots(
                &state["image"],
                &format!("{prefix}/states/{index}/image"),
                output,
            );
        }
    }
    for key in [
        "state",
        "idle",
        "on push",
        "off",
        "on",
        "repeat",
        "edge_layout",
        "slice_sources",
        "left",
        "center",
        "right",
        "top",
        "bottom",
    ] {
        if let Some(child) = value.get(key) {
            source_slots(child, &format!("{prefix}/{key}"), output);
        }
    }
}

pub(in crate::scene_view) fn replace_slot(
    source: &mut Value,
    kind: Kind,
    choice: &Choice,
) -> Result<(), String> {
    if choice.path.to_ascii_lowercase().ends_with(".plist") {
        let fields = source.as_object_mut().ok_or("素材の参照形式が不正です。")?;
        fields.shift_remove("file");
        fields.shift_remove("uv");
        fields.insert(
            "source".into(),
            serde_json::json!({"type":"plist_sprite","plist":choice.path,"sprite":choice.variant}),
        );
    } else {
        let fields = source.as_object_mut().ok_or("素材の参照形式が不正です。")?;
        fields.shift_remove("source");
        fields.insert("file".into(), serde_json::json!(choice.path));
        if matches!(
            kind,
            Kind::Image | Kind::Button | Kind::Toggle | Kind::Cycle
        ) {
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
    pub(in crate::scene_view) fn replace_material(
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
            });
            crate::list_ui::path_label(ui, current);
        }
        let Some(choice) = self.replace_picker.show(ui, root) else {
            return false;
        };
        let Some(target) = self.replace_target.take() else {
            return false;
        };
        let result = (|| {
            let mut next = record.clone();
            let source = next
                .pointer_mut(&target)
                .ok_or("素材の設定先が見つかりません。")?;
            replace_slot(source, kind, &choice)?;
            if kind == Kind::Animation {
                crate::asset_views::animation_view::Animation::load(root, &next)?;
            } else if matches!(kind, Kind::Image | Kind::Button | Kind::Toggle) {
                let source = next
                    .pointer(&target)
                    .ok_or("素材の設定先が見つかりません。")?;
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

    #[test]
    fn narrow_source_browser_navigates_long_folder_names_in_one_line() {
        let root =
            std::env::temp_dir().join(format!("tools-narrow-browser-{}", std::process::id()));
        let folder = "deep_folder_with_a_very_long_name_for_navigation";
        std::fs::create_dir_all(root.join("assets/image").join(folder)).unwrap();
        let mut picker = MaterialPicker::default();
        picker.begin_source_browser(&root, Kind::Image, "./assets/image/file.png", "");
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300., 450.));
        let render = |picker: &mut MaterialPicker, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        picker.show_source_browser(ui, &root);
                    });
                },
            )
        };
        let output = render(&mut picker, vec![]);
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().contains("deep_folder") => {
                    assert_eq!(text.galley.rows.len(), 1);
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap();
        let click = |picker: &mut MaterialPicker, point| {
            render(picker, vec![egui::Event::PointerMoved(point)]);
            for pressed in [true, false] {
                render(
                    picker,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        };
        click(&mut picker, point);
        assert_eq!(picker.folder, format!("assets/image/{folder}"));
        let output = render(&mut picker, vec![]);
        let parent = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "上へ" => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap();
        click(&mut picker, parent);
        assert_eq!(picker.folder, "assets/image");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn material_picker_modal_does_not_grow_across_frames() {
        let root =
            std::env::temp_dir().join(format!("tools-material-modal-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/image")).unwrap();
        for index in 0..80 {
            std::fs::write(root.join(format!("assets/image/{index}.png")), []).unwrap();
        }
        let (_, png) = tools_platform::invoke(
            &serde_json::json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        std::fs::write(root.join("assets/image/0.png"), png).unwrap();
        let mut picker = MaterialPicker::default();
        picker.begin(&root, Kind::Image, "./assets/image/0.png");
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 640.0));
        let mut heights = Vec::new();
        for _ in 0..12 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        picker.show(ui, &root);
                    });
                },
            );
            let rect = egui::AreaState::load(&ctx, egui::Id::new("scene-material-picker"))
                .unwrap()
                .rect();
            heights.push(rect.height());
        }
        assert!(
            heights[11] < screen.height(),
            "modal exceeds screen: {heights:?}"
        );
        assert!(
            (heights[11] - heights[8]).abs() < 2.0,
            "modal height keeps changing: {heights:?}"
        );
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    picker.show(ui, &root);
                });
            },
        );
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "0.png" => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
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
                        picker.show(ui, &root);
                    });
                },
            );
        }
        assert_eq!(picker.selected, "./assets/image/0.png");
        assert!(picker.preview_texture.is_some());
        let mut selected_heights = Vec::new();
        for _ in 0..10 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        picker.show(ui, &root);
                    });
                },
            );
            selected_heights.push(
                egui::AreaState::load(&ctx, egui::Id::new("scene-material-picker"))
                    .unwrap()
                    .rect()
                    .height(),
            );
        }
        assert!(selected_heights[9] < screen.height());
        assert!(
            (selected_heights[9] - selected_heights[6]).abs() < 2.0,
            "selected material grows dialog: {selected_heights:?}"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
