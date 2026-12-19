mod audio;
mod background_editor;
mod camera;
mod clipboard;
mod conversion;
mod creation;
mod event_editor;

mod groups;
mod handles;
mod import_scene;
mod inspector;
mod material_picker;
mod navigation;
mod overlays;
mod playback;
mod resources;
mod scroll;
mod shortcuts;
mod source_editor;
#[cfg(test)]
mod tests;
mod text_editor;
mod transition_editor;
mod uv_editor;
mod window_editor;
use eframe::egui;
use scene_logic::{
    document::{FrameAsset, FrameLabel, FrameState, SceneDocument},
    drawing::Surface,
    edit::{AssetRef, Kind},
    geometry::Viewport,
};
use serde_json::Value;
use std::collections::BTreeMap;
use tools_desktop::{
    Document,
    scene::{self, AssetImage},
};

type LabelTexture = (FrameLabel, egui::TextureHandle, scene::Pixels);
fn kind_label(kind: scene_logic::edit::Kind) -> &'static str {
    use scene_logic::edit::Kind;
    match kind {
        Kind::Image => "画像",
        Kind::Button => "ボタン",
        Kind::Toggle => "トグル",
        Kind::Window => "スライス",
        Kind::Animation => "アニメーション",
        Kind::Background => "背景",
        Kind::Bgm => "BGM",
        Kind::Se => "SE",
    }
}
struct Ready {
    image: AssetImage,
    key: Value,
    texture: egui::TextureHandle,
    alternate: Option<(AssetImage, egui::TextureHandle)>,
    failed: bool,
}

#[derive(Default)]
pub struct SceneEditor {
    uv_editor: uv_editor::UvEditor,
    source_editor: source_editor::SourceEditor,
    window_editor: window_editor::WindowEditor,
    transition_editor: transition_editor::TransitionEditor,
    text_editor: text_editor::TextEditor,
    event_editor: event_editor::EventEditor,
    workspace_id: Option<egui::Id>,
    layer_focus: Option<egui::Id>,
    layer_anchor: Option<AssetRef>,
    rename_open: bool,
    audio: audio::AudioPanel,
    background_editor: background_editor::BackgroundEditor,
    source: String,
    file: String,
    root: std::path::PathBuf,
    assets: BTreeMap<AssetRef, Ready>,
    labels: BTreeMap<AssetRef, Vec<Option<LabelTexture>>>,
    label_keys: BTreeMap<AssetRef, Value>,
    selected: Option<AssetRef>,
    selected_roots: std::collections::BTreeSet<AssetRef>,
    clipboard: Option<clipboard::Clipboard>,
    import_scene: import_scene::ImportScene,
    error: String,
    drag_origins: BTreeMap<AssetRef, [f64; 2]>,
    drag_start: Option<egui::Pos2>,
    dragging: bool,
    history_start: Option<String>,
    nudge_session: Option<(egui::Key, egui::Id, Vec<AssetRef>)>,
    nudge_repeat: bool,
    scroll: scroll::ScrollState,
    preview_scroll: scroll::ScrollState,
    camera: camera::Camera,
    handles: handles::Handles,
    marquee_start: Option<egui::Pos2>,
    group_panel: groups::GroupPanel,
    rename: String,
    create_name: String,
    create_path: String,
    create_key: String,
    create_kind: usize,
    create_mode: creation::Mode,
    create_group: String,
    create_count: u64,
    create_initial: u64,
    create_sprite: String,
    create_picker: material_picker::MaterialPicker,
    add_open: bool,
    create_position: Option<[f64; 2]>,
    groups_open: bool,
    audio_open: bool,
    layer_search: String,
    focus_layer_search: bool,
    editor_visibility: BTreeMap<String, bool>,
    sync_preview_visibility: bool,
    move_scroll_frames: bool,
    frame_drag: scroll::FrameDrag,
    layer_drag: Option<AssetRef>,
    replace_picker: material_picker::MaterialPicker,
    replace_target: Option<String>,
    animations: BTreeMap<AssetRef, (Value, crate::animation_view::Animation)>,
    next_animation_texture: u32,
    playback: playback::Playback,
    preview: bool,
    destination: Option<Document>,
    pending_scene: Option<std::sync::mpsc::Receiver<Result<resources::LoadedScene, String>>>,
    preview_origin: Option<(std::path::PathBuf, String)>,
    preview_condition: String,
    entering_preview_scene: bool,
    preview_on: std::collections::BTreeSet<String>,
    preview_groups: BTreeMap<String, bool>,
    preview_known: std::collections::BTreeSet<String>,
    pointer: scene_logic::input::Input<AssetRef>,
    revision: u64,
    gpu: Option<tools_platform::gpu::Renderer>,
    gpu_texture: crate::gpu_canvas::SceneComposite,
    preview_gpu_texture: crate::gpu_canvas::SceneComposite,
    overlays: overlays::OverlayPreview,
    overlay_pass: Option<overlays::OverlayPass>,
}

impl SceneEditor {
    pub fn focus_search(&mut self) {
        self.focus_layer_search = true;
    }

    pub fn stop_audio(&mut self) {
        self.import_scene = Default::default();
        self.uv_editor = Default::default();
        self.source_editor = Default::default();
        self.window_editor = Default::default();
        self.background_editor = Default::default();
        self.transition_editor = Default::default();
        self.text_editor = Default::default();
        self.event_editor = Default::default();
        self.create_picker.close();
        self.replace_picker.close();
        self.rename_open = false;
        self.add_open = false;
        self.groups_open = false;
        self.audio_open = false;
        self.workspace_id = None;
        self.layer_focus = None;
        self.layer_anchor = None;
        self.audio.stop();
        self.destination = None;
        self.pending_scene = None;
        self.overlays = Default::default();
        self.preview_origin = None;
        self.clipboard = None;
        self.selected_roots.clear();
        self.history_start = None;
        self.nudge_session = None;
        self.nudge_repeat = false;
        self.drag_start = None;
        self.drag_origins.clear();
        self.dragging = false;
    }
    pub fn history_previous(&mut self, previous: String) -> Option<String> {
        if self.nudge_repeat {
            return None;
        }
        if self.dragging {
            self.history_start.get_or_insert(previous);
            None
        } else {
            Some(self.history_start.take().unwrap_or(previous))
        }
    }
    pub fn modal_open(&self) -> bool {
        self.uv_editor.active()
            || self.source_editor.active()
            || self.window_editor.active()
            || self.background_editor.active()
            || self.transition_editor.active()
            || self.text_editor.active()
            || self.event_editor.active()
            || self.import_scene.active()
            || self.rename_open
            || self.create_picker.active()
            || self.replace_picker.active()
            || self.add_open
            || self.groups_open
            || self.audio_open
    }
    pub fn workspace_focused(&self, ctx: &egui::Context) -> bool {
        [self.workspace_id, self.layer_focus]
            .into_iter()
            .flatten()
            .any(|id| ctx.memory(|memory| memory.has_focus(id)))
    }
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        self.dragging = false;
        self.nudge_repeat = false;
        let origin = (document.root().to_owned(), document.file.clone());
        if self.preview_origin.as_ref() != Some(&origin) {
            self.overlays = Default::default();
            self.import_scene = Default::default();
            self.uv_editor = Default::default();
            self.source_editor = Default::default();
            self.window_editor = Default::default();
            self.background_editor = Default::default();
            self.transition_editor = Default::default();
            self.text_editor = Default::default();
            self.event_editor = Default::default();
            self.create_picker.close();
            self.replace_picker.close();
            self.replace_target = None;
            self.create_path.clear();
            self.create_name.clear();
            self.rename_open = false;
            self.workspace_id = None;
            self.layer_focus = None;
            self.layer_anchor = None;
            self.editor_visibility.clear();
            self.sync_preview_visibility = false;
            self.move_scroll_frames = false;
            self.frame_drag = Default::default();
            self.layer_drag = None;
            self.preview_scroll = Default::default();
            self.playback = Default::default();
            self.entering_preview_scene = true;
            self.layer_search.clear();
            if self
                .preview_origin
                .as_ref()
                .is_some_and(|previous| previous.0 != origin.0)
            {
                self.clipboard = None;
            }
            self.selected_roots.clear();
            self.history_start = None;
            self.nudge_session = None;
            self.drag_start = None;
            self.drag_origins.clear();
            self.destination = None;
            self.pending_scene = None;
            self.preview_origin = Some(origin);
        }
        if let Some(pending) = self.pending_scene.take() {
            match pending.try_recv() {
                Ok(Ok(loaded)) => self.install_scene(loaded, ui.ctx()),
                Ok(Err(error)) => *status = error,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *status = "Scene loading stopped".into()
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    ui.label("シーンを読み込み中…");
                    if !ui.button("キャンセル").clicked() {
                        self.pending_scene = Some(pending);
                    }
                    self.audio.poll(ui);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                    return;
                }
            }
        }
        if let Some(mut destination) = self.destination.take() {
            ui.label(&destination.file);
            if !ui.button("編集中のシーンに戻る").clicked() {
                let mode = self.preview;
                self.preview = true;
                self.show_scene(ui, &mut destination, status, true, false);
                self.preview = mode;
                if self.destination.is_none() {
                    self.destination = Some(destination);
                }
                return;
            }
            self.audio.stop();
            self.entering_preview_scene = true;
        }
        self.show_scene(ui, document, status, false, false);
    }

    fn show_scene(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
        destination: bool,
        embedded: bool,
    ) {
        if self.entering_preview_scene {
            self.audio.begin_scene();
        }
        if self.root != document.root() || self.file != document.file {
            if !self.entering_preview_scene {
                self.audio.stop();
            }
            self.group_panel = Default::default();
        }
        let mut value =
            match tools_core::json::parse(document.text.as_bytes(), tools_platform::read::MAX_READ)
            {
                Ok(value) => value,
                Err(error) => {
                    self.audio.stop();
                    ui.colored_label(egui::Color32::LIGHT_RED, &error);
                    *status = error;
                    return;
                }
            };
        let scene = match SceneDocument::from_value(value.clone(), None) {
            Ok(scene) => scene,
            Err(error) => {
                self.audio.stop();
                ui.colored_label(egui::Color32::LIGHT_RED, &error);
                *status = error;
                return;
            }
        };
        self.audio.poll(ui);
        let mut preview_changed = false;
        let mut refresh = false;
        if !embedded {
            ui.horizontal_wrapped(|ui| {
                if !destination {
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("別シーンからコピー"))
                        .clicked()
                        && let Err(error) = self.import_scene.open(document)
                    {
                        *status = error;
                    }
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("要素を追加"))
                        .clicked()
                    {
                        self.create_position = None;
                        self.create_mode = creation::Mode::Normal;
                        self.add_open = true;
                    }
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("スクロール・グループ"))
                        .clicked()
                    {
                        self.groups_open = true;
                    }
                    preview_changed = ui.checkbox(&mut self.preview, "操作プレビュー").changed();
                }
                if ui.button("音声管理").clicked() {
                    self.audio_open = true;
                }
                refresh = ui.button("素材を再読込").clicked();
                if self.preview {
                    self.playback.controls(ui, &mut self.pointer);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.preview_condition)
                            .hint_text("試験用の遷移条件")
                            .char_limit(128)
                            .desired_width(130.0),
                    );
                }
            });
            if !destination
                && let Some((next, selected)) =
                    self.import_scene.show(ui.ctx(), document, &scene, status)
            {
                match scene::edited_value(&value, next).and_then(|next| {
                    serde_json::to_string_pretty(&next).map_err(|error| error.to_string())
                }) {
                    Ok(text) => {
                        document.text = text;
                        self.selected = selected.last().cloned();
                        self.selected_roots = selected;
                        status.clear();
                    }
                    Err(error) => *status = error,
                }
                return;
            }
            if !destination
                && !self.preview
                && self
                    .overlays
                    .edit(ui, document.root(), &scene, &mut value, status)
            {
                match serde_json::to_string_pretty(&value) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                }
                return;
            }
            if self.audio_open
                && let Ok(layout) = scene.layout()
            {
                let mut open = self.audio_open;
                egui::Window::new("音声管理")
                    .open(&mut open)
                    .vscroll(true)
                    .show(ui.ctx(), |ui| self.audio.show(ui, document.root(), &layout));
                self.audio_open = open;
            }
            let mut inserted = None;
            if !destination && self.add_open {
                let mut open = self.add_open;
                egui::Window::new("要素を追加")
                    .open(&mut open)
                    .default_width(420.0)
                    .show(ui.ctx(), |ui| {
                        inserted = self.insert_panel(ui, document, &scene, &value, status);
                    });
                self.add_open = open;
            }
            if let Some(next) = inserted {
                match serde_json::to_string_pretty(&next) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                };
                self.add_open = false;
                return;
            }
            if !destination
                && self
                    .background_editor
                    .show(ui, document.root(), &scene, &mut value, status)
            {
                match serde_json::to_string_pretty(&value) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                }
                return;
            }
            let mut grouped = None;
            if !destination && self.groups_open {
                let mut open = self.groups_open;
                egui::Window::new("スクロール・グループ")
                    .open(&mut open)
                    .vscroll(true)
                    .show(ui.ctx(), |ui| {
                        grouped = self.group_panel.show(ui, &scene, &value, status);
                    });
                self.groups_open = open;
            }
            if let Some(next) = grouped {
                match serde_json::to_string_pretty(&next) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                };
                return;
            }
        }
        let scene_changed = self.file != document.file || self.root != document.root();
        let reload = self.source != document.text || scene_changed || refresh;
        if refresh {
            self.overlays = Default::default();
            scene::clear_image_cache();
            self.audio.clear_cache();
            crate::animation_view::clear_asset_names();
            self.assets.clear();
            self.labels.clear();
            self.label_keys.clear();
            self.animations.clear();
            self.playback.restart(ui.input(|input| input.time));
        }
        if reload {
            self.reload(ui.ctx(), document, &scene, BTreeMap::new());
        }
        if self.entering_preview_scene {
            self.scroll = Default::default();
            self.playback.restart(ui.input(|input| input.time));
        }
        let (prepared, diagnostics) = match scene.prepare_editor(scene::LIMITS) {
            Ok(result) => result,
            Err(error) => {
                let error = format!("{}: {error:?}", scene.scene);
                ui.colored_label(egui::Color32::LIGHT_RED, &error);
                *status = error;
                return;
            }
        };
        if reload {
            use scene_logic::document::{DocumentLoadError, DocumentPrepareError};
            for diagnostic in &diagnostics {
                let reference = match diagnostic {
                    DocumentPrepareError::Placement(reference, _)
                    | DocumentPrepareError::Window(reference, _)
                    | DocumentPrepareError::Animation(reference)
                    | DocumentPrepareError::Dependency(DocumentLoadError::Asset(reference, _)) => {
                        reference
                    }
                    _ => continue,
                };
                if matches!(
                    reference.parts().0,
                    scene_logic::edit::Kind::Bgm | scene_logic::edit::Kind::Se
                ) || self.assets.get(reference).is_some_and(|ready| ready.failed)
                {
                    continue;
                }
                let node = &prepared.layout.nodes[reference];
                let id = prepared
                    .layout
                    .nodes
                    .keys()
                    .position(|key| key == reference)
                    .unwrap_or_default() as u32;
                self.animations.remove(reference);
                self.assets.insert(
                    reference.clone(),
                    resources::placeholder(ui.ctx(), reference, node.data, id, node.data.clone()),
                );
            }
        }
        if !diagnostics.is_empty() || !self.error.is_empty() {
            ui.collapsing(
                "素材・Sceneの警告（編集を継続できます）",
                |ui| {
                    for diagnostic in &diagnostics {
                        ui.colored_label(egui::Color32::YELLOW, format!("{diagnostic:?}"));
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(egui::Color32::YELLOW, &self.error);
                    }
                },
            );
        }
        if reload {
            self.reload_labels(ui.ctx(), document, &prepared);
        }
        let entering_scene = std::mem::take(&mut self.entering_preview_scene);
        if preview_changed || entering_scene {
            if self.preview {
                self.audio.automatic_bgm(document.root(), &prepared.layout);
            } else {
                self.audio.stop();
            }
        }
        if reload || preview_changed || entering_scene {
            let known = prepared
                .layout
                .nodes
                .keys()
                .filter(|reference| reference.parts().0 == Kind::Toggle)
                .map(|reference| reference.as_str().to_owned())
                .collect::<std::collections::BTreeSet<_>>();
            if scene_changed || preview_changed || entering_scene || refresh {
                self.preview_on = prepared.initial_on.clone();
                self.preview_groups.clear();
            } else {
                self.preview_on
                    .retain(|reference| known.contains(reference));
                self.preview_on
                    .extend(prepared.initial_on.difference(&self.preview_known).cloned());
            }
            self.preview_known = known;
            self.pointer.cancel();
            self.playback.press = None;
            self.revision = self.revision.wrapping_add(1);
        }
        if preview_changed || entering_scene {
            self.overlays.reset(ui.ctx());
        }
        if self.overlay_pass.is_none()
            && self.preview
            && let Err(error) = self.overlays.sync(ui.ctx(), document.root(), &scene)
        {
            ui.colored_label(egui::Color32::LIGHT_RED, &error);
            *status = error;
        }
        let graph = scene.visibility_graph(&prepared.layout).ok();
        let active_on = if self.preview || self.sync_preview_visibility {
            self.preview_on.iter().map(String::as_str).collect()
        } else {
            prepared.initial_on.iter().map(String::as_str).collect()
        };
        let overrides = self
            .preview_groups
            .iter()
            .map(|(name, visible)| (name.as_str(), *visible))
            .collect();
        let visibility = graph
            .as_ref()
            .map(|graph| graph.visibility(&active_on, &overrides));
        let mut visible = if self.preview || self.sync_preview_visibility {
            visibility
                .as_ref()
                .map(|v| v.nodes.iter().map(|name| (*name).to_owned()).collect())
                .unwrap_or_else(|| prepared.initial_visible.clone())
        } else {
            prepared.initial_visible.clone()
        };
        if !self.preview {
            for (name, shown) in &self.editor_visibility {
                if *shown && !self.sync_preview_visibility {
                    visible.insert(name.clone());
                } else if !*shown {
                    visible.remove(name);
                }
            }
        }
        let labels = self
            .labels
            .iter()
            .map(|(reference, labels)| {
                (
                    reference.clone(),
                    labels
                        .iter()
                        .map(|label| label.as_ref().map(|(frame, _, _)| *frame))
                        .collect(),
                )
            })
            .collect();
        let mut animation_parts = BTreeMap::new();
        let mut animation_bounds = BTreeMap::new();
        let now = ui.input(|input| input.time);
        for (reference, (_, animation)) in &mut self.animations {
            if visible.contains(reference.as_str()) {
                match animation.pose(
                    document.root(),
                    ui.ctx(),
                    self.playback.time(reference, now),
                    &mut self.next_animation_texture,
                ) {
                    Ok((parts, bounds)) => {
                        animation_parts.insert(reference.clone(), parts);
                        animation_bounds.insert(reference.clone(), bounds);
                    }
                    Err(error) => {
                        *status = format!("{}: {error}", reference.as_str());
                        if !self.assets.contains_key(reference) {
                            let node = &prepared.layout.nodes[reference];
                            let id = prepared
                                .layout
                                .nodes
                                .keys()
                                .position(|key| key == reference)
                                .unwrap_or_default() as u32;
                            self.assets.insert(
                                reference.clone(),
                                resources::placeholder(
                                    ui.ctx(),
                                    reference,
                                    node.data,
                                    id,
                                    node.data.clone(),
                                ),
                            );
                        }
                    }
                }
            }
        }
        for reference in animation_parts.keys() {
            self.assets.remove(reference);
        }
        if self.animations.keys().any(|reference| {
            visible.contains(reference.as_str()) && self.playback.running(reference)
        }) {
            ui.ctx().request_repaint();
        }
        let pressed = self
            .pointer
            .active_press()
            .and_then(|press| match &press.target {
                scene_logic::input::Target::Button(reference) => Some(reference.clone()),
                _ => None,
            });
        let selected_assets: BTreeMap<_, _> = self
            .assets
            .iter()
            .map(|(reference, ready)| {
                let alternate = match reference.parts().0 {
                    scene_logic::edit::Kind::Toggle => active_on.contains(reference.as_str()),
                    scene_logic::edit::Kind::Button => {
                        self.preview && pressed.as_ref() == Some(reference)
                    }
                    _ => false,
                };
                let (image, texture) = if alternate {
                    ready
                        .alternate
                        .as_ref()
                        .map(|(image, texture)| (image, texture))
                        .unwrap_or((&ready.image, &ready.texture))
                } else {
                    (&ready.image, &ready.texture)
                };
                (reference.clone(), (image, texture, ready.image.bounds))
            })
            .collect();
        let textures: BTreeMap<_, _> = selected_assets
            .values()
            .flat_map(|(image, texture, _)| {
                image
                    .patches
                    .iter()
                    .map(|patch| (patch.texture, texture.id()))
            })
            .chain(self.labels.values().flatten().filter_map(|label| {
                label
                    .as_ref()
                    .map(|(frame, texture, _)| (frame.texture, texture.id()))
            }))
            .chain(
                self.animations
                    .values()
                    .flat_map(|(_, animation)| animation.textures()),
            )
            .collect();
        let mut assets: BTreeMap<_, _> = selected_assets
            .iter()
            .map(|(reference, (image, _, idle_bounds))| {
                (
                    reference.clone(),
                    FrameAsset {
                        local_bounds: if reference.parts().0 == scene_logic::edit::Kind::Button {
                            *idle_bounds
                        } else {
                            image.bounds
                        },
                        patches: &image.patches,
                        enabled: !self.assets[reference].failed,
                    },
                )
            })
            .collect();
        for (reference, bounds) in animation_bounds {
            assets.insert(
                reference,
                FrameAsset {
                    local_bounds: bounds,
                    patches: &[],
                    enabled: true,
                },
            );
        }
        let available = ui.available_size();
        let (workspace, _) = ui.allocate_exact_size(
            egui::vec2(
                available.x.max(1.0),
                available.y.max(if embedded { 1.0 } else { 160.0 }),
            ),
            egui::Sense::hover(),
        );
        let gap = 8.0;
        let inspector_width = if self.preview {
            0.0
        } else {
            (workspace.width() * 0.36)
                .max(215.0)
                .min(workspace.width() * 0.48)
        };
        let left_rect = egui::Rect::from_min_max(
            workspace.min,
            egui::pos2(
                workspace.right() - inspector_width - if self.preview { 0.0 } else { gap },
                workspace.bottom(),
            ),
        );
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(
                (left_rect.right() + gap).min(workspace.right()),
                workspace.top(),
            ),
            workspace.max,
        );
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-workspace-left")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-workspace-right")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        let ui = &mut left;
        if !self.preview {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.sync_preview_visibility, "プレビュー表示を同期");
                ui.checkbox(&mut self.move_scroll_frames, "スクロール枠を移動");
            });
            self.camera.toolbar(ui);
        }
        let canvas_height = if self.preview {
            ui.available_height().max(1.0)
        } else {
            (ui.available_height() * 0.57).max(100.0)
        };
        let size = egui::vec2(ui.available_width().max(1.0), canvas_height);
        let (response, painter) = if let Some(pass) = &self.overlay_pass {
            (pass.response.clone(), ui.painter_at(pass.response.rect))
        } else {
            ui.allocate_painter(size, egui::Sense::click_and_drag())
        };
        self.workspace_id = Some(response.id);
        if response.clicked() || response.secondary_clicked() || response.drag_started() {
            response.request_focus();
            if !self.preview {
                shortcuts::lock_arrow_focus(ui.ctx(), response.id);
            }
        }
        if !self.preview && response.has_focus() {
            shortcuts::lock_arrow_focus(ui.ctx(), response.id);
        }
        let dimensions = [
            f64::from(response.rect.width()),
            f64::from(response.rect.height()),
        ];
        let Some(mut view) = Viewport::show_all(dimensions, [0.0; 4]) else {
            return;
        };
        if !self.preview {
            view = self.camera.view(ui, &response, view);
        }
        let Some(surface) = Surface::from_css(dimensions, f64::from(ui.ctx().pixels_per_point()))
        else {
            return;
        };
        let visible_groups = if self.preview {
            visibility
                .as_ref()
                .map(|visibility| visibility.groups.clone())
                .unwrap_or_else(|| {
                    prepared
                        .initial_groups
                        .iter()
                        .map(|(name, shown)| (name.as_str(), *shown))
                        .collect()
                })
        } else {
            prepared
                .initial_groups
                .iter()
                .map(|(name, shown)| (name.as_str(), *shown))
                .collect()
        };
        let mut overlay_batches = Vec::new();
        let mut input_allowed = true;
        if self.preview {
            if let Some(pass) = &mut self.overlay_pass {
                let position = ui
                    .input(|input| input.pointer.interact_pos())
                    .filter(|point| response.rect.contains(*point));
                let positions = self
                    .scroll
                    .positions
                    .iter()
                    .map(|(name, position)| (name.as_str(), *position))
                    .collect();
                let frame = prepared.frame(
                    &assets,
                    &FrameState {
                        visible: &visible,
                        scroll_positions: &positions,
                        pressed: pressed.as_ref(),
                    },
                );
                let hit = position.is_some_and(|point| {
                    let local = point - response.rect.min;
                    let point = [f64::from(local.x), f64::from(local.y)];
                    (self.playback.interactive()
                        && (!frame.hits(view, point).is_empty()
                            || frame
                                .frontmost_visual_path(view, &[point])
                                .is_some_and(|reference| reference.parts().0 == Kind::Animation)
                            || scene
                                .assets
                                .background
                                .get("main")
                                .is_some_and(|record| record.get("button").is_some())
                                && view
                                    .surface_clip(None)
                                    .is_some_and(|rect| rect.contains(point))))
                        || scene_logic::scroll::last_scroll_target(
                            view,
                            point,
                            prepared
                                .scroll_groups
                                .iter()
                                .filter(|(name, _)| visible_groups.get(*name) == Some(&true))
                                .map(|(name, group)| (*name, group.viewport)),
                        )
                        .is_some()
                });
                pass.claimed = pass.allowed
                    && (hit
                        || self.pointer.active_press().is_some()
                        || self.playback.press.is_some()
                        || self.scroll.is_dragging());
                input_allowed = pass.allowed;
            } else {
                let rendered = self.overlays.render(
                    ui,
                    &response,
                    status,
                    &self.preview_condition,
                    self.playback.paused(),
                    self.playback.interactive(),
                );
                overlay_batches = rendered.batches;
                input_allowed = !rendered.claimed;
                if let Some(next) = rendered.transition {
                    self.pending_scene = Some(next);
                }
            }
        }
        if input_allowed
            && self.scroll.update(
                ui,
                &response,
                view,
                scroll::ScrollFrame {
                    value: &value,
                    prepared: &prepared,
                    assets: &assets,
                    visible: visible_groups,
                    preview: self.preview,
                },
            )
        {
            self.pointer.cancel();
        }
        if !input_allowed {
            self.scroll.cancel_drag();
        }
        let positions = self
            .scroll
            .positions
            .iter()
            .map(|(name, position)| (name.as_str(), *position))
            .collect();
        let frame = prepared.frame(
            &assets,
            &FrameState {
                visible: &visible,
                scroll_positions: &positions,
                pressed: pressed.as_ref(),
            },
        );
        let plans = frame.draw_with_resources(view, surface, &labels, &animation_parts);
        let pixels = selected_assets
            .values()
            .flat_map(|(image, _, _)| {
                image
                    .patches
                    .iter()
                    .map(|patch| (patch.texture, image.pixels.clone()))
            })
            .chain(self.labels.values().flatten().filter_map(|label| {
                label
                    .as_ref()
                    .map(|(frame, _, pixels)| (frame.texture, pixels.clone()))
            }))
            .chain(self.animations.values().flat_map(|(_, animation)| {
                animation
                    .gpu_pixels()
                    .map(|(id, pixels)| (id, pixels.clone()))
            }))
            .collect();
        let batch = overlays::DrawBatch {
            plans: plans
                .into_iter()
                .map(|(reference, plan)| (reference.clone(), plan))
                .collect(),
            textures,
            pixels,
        };
        if let Some(pass) = &mut self.overlay_pass {
            pass.batch = Some(batch);
        } else {
            painter.rect_filled(response.rect, 0.0, egui::Color32::BLACK);
            overlay_batches.insert(0, batch);
            if let Err(error) = overlays::draw_batches(
                &painter,
                response.rect,
                surface,
                overlay_batches,
                &mut self.gpu_texture,
                &mut self.gpu,
            ) {
                *status = error;
            }
        }
        if self.preview {
            if let (Some(graph), Some(visibility)) = (graph.as_ref(), visibility.as_ref()) {
                let context = scene_logic::input::Context {
                    scene_instance: 1,
                    layout_revision: self.revision,
                };
                let point = (input_allowed && self.playback.interactive())
                    .then(|| ui.input(|input| input.pointer.interact_pos()))
                    .flatten();
                let hits = point
                    .filter(|point| response.rect.contains(*point))
                    .map(|point| {
                        let local = point - response.rect.min;
                        frame
                            .hits(view, [f64::from(local.x), f64::from(local.y)])
                            .into_iter()
                            .map(|hit| scene_logic::input::Hit {
                                target: match hit.target {
                                    scene_logic::input::Target::Button(a) => {
                                        scene_logic::input::Target::Button(a.clone())
                                    }
                                    scene_logic::input::Target::Toggle(a) => {
                                        scene_logic::input::Target::Toggle(a.clone())
                                    }
                                    scene_logic::input::Target::Background(a) => {
                                        scene_logic::input::Target::Background(a.clone())
                                    }
                                },
                                enabled: hit.enabled,
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let background = point.and_then(|point| {
                    let local = point - response.rect.min;
                    let position = [f64::from(local.x), f64::from(local.y)];
                    let within = (0..2).all(|axis| {
                        (view.origin[axis]..view.origin[axis] + view.size[axis])
                            .contains(&position[axis])
                    });
                    let reference = AssetRef::parse("background.main")?;
                    (within
                        && scene
                            .assets
                            .background
                            .get("main")
                            .is_some_and(|record| record.get("button").is_some()))
                    .then_some(reference)
                });
                let background_target = background
                    .clone()
                    .map(scene_logic::input::Target::Background);
                let top = hits
                    .iter()
                    .rev()
                    .find(|hit| hit.enabled)
                    .map(|hit| &hit.target)
                    .or({
                        if hits.is_empty() {
                            background_target.as_ref()
                        } else {
                            None
                        }
                    });
                if input_allowed
                    && self.playback.interactive()
                    && response.hovered()
                    && ui.input(|input| input.pointer.primary_pressed())
                {
                    let animation = point.and_then(|point| {
                        let local = point - response.rect.min;
                        frame
                            .frontmost_visual_path(
                                view,
                                &[[f64::from(local.x), f64::from(local.y)]],
                            )
                            .filter(|reference| reference.parts().0 == Kind::Animation)
                    });
                    if let Some(reference) = animation {
                        self.pointer.cancel();
                        self.playback.press = Some((reference.clone(), self.revision));
                    } else {
                        self.playback.press = None;
                        self.pointer.press(
                            context,
                            0,
                            &hits,
                            background,
                            scene_logic::input::HitSelection::Frontmost,
                        );
                    }
                }
                if ui.input(|input| input.pointer.primary_released()) {
                    if let Some((reference, revision)) = self.playback.press.take() {
                        let hit = point.and_then(|point| {
                            let local = point - response.rect.min;
                            frame.frontmost_visual_path(
                                view,
                                &[[f64::from(local.x), f64::from(local.y)]],
                            )
                        });
                        if revision == self.revision && hit == Some(&reference) {
                            if self.playback.toggle_asset(&reference, now) {
                                self.audio
                                    .effect(document.root(), &prepared.layout, &reference);
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                    if let Some(release) = self.pointer.release_over(0, context, false, top)
                        && release.activate
                    {
                        match release.press.target {
                            scene_logic::input::Target::Toggle(reference) => match graph
                                .propose_toggle(reference.as_str(), true, &active_on, visibility)
                            {
                                Ok(next) => {
                                    self.preview_on = next.into_iter().map(str::to_owned).collect();
                                    self.audio.effect(
                                        document.root(),
                                        &prepared.layout,
                                        &reference,
                                    );
                                }
                                Err(error) => *status = format!("{error:?}"),
                            },
                            scene_logic::input::Target::Button(reference) => {
                                let result = (|| -> Result<(), String> {
                                    let actions = prepared
                                        .bind_actions(std::iter::empty(), &BTreeMap::new())
                                        .map_err(|e| format!("{e:?}"))?;
                                    let release = scene_logic::input::Release {
                                        press: scene_logic::input::Press {
                                            pointer: 0,
                                            target: scene_logic::input::Target::Button(&reference),
                                            context,
                                        },
                                        activate: true,
                                    };
                                    if let Some(scene_logic::document::ControlIntent::Button(
                                        intent,
                                    )) = actions.intent(release).map_err(|e| format!("{e:?}"))?
                                    {
                                        let mut overrides = self
                                            .preview_groups
                                            .iter()
                                            .map(|(name, visible)| (name.as_str(), *visible))
                                            .collect();
                                        intent
                                            .apply_scroll(&visibility.groups, &mut overrides)
                                            .map_err(|e| format!("{e:?}"))?;
                                        self.preview_groups = overrides
                                            .into_iter()
                                            .map(|(name, visible)| (name.to_owned(), visible))
                                            .collect();
                                        if let Some(next) = intent
                                            .next_scene(
                                                scene_logic::document::ActionOutcome::NoAction,
                                                |condition| {
                                                    Some(condition == self.preview_condition)
                                                },
                                            )
                                            .map_err(|e| format!("{e:?}"))?
                                        {
                                            self.pending_scene = Some(Self::request_scene(
                                                ui.ctx(),
                                                document.root(),
                                                next,
                                                Self::texture_pool(&self.assets),
                                            ));
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                    Ok(())
                                })();
                                if let Err(error) = result {
                                    *status = error;
                                } else {
                                    self.audio.effect(
                                        document.root(),
                                        &prepared.layout,
                                        &reference,
                                    );
                                }
                            }
                            scene_logic::input::Target::Background(reference) => {
                                let button = &prepared.layout.nodes[&reference].data["button"];
                                self.audio
                                    .effect_record(document.root(), &prepared.layout, button);
                                if let Some(transition) = button.get("transition") {
                                    let next =
                                        scene_logic::document::TransitionBinding::parse(transition)
                                            .map_err(|error| format!("{error:?}"))
                                            .and_then(|binding| {
                                                binding
                                                    .as_transition()
                                                    .resolve(|condition| {
                                                        Some(condition == self.preview_condition)
                                                    })
                                                    .map(|name| {
                                                        name.map(|name| name.as_str().to_owned())
                                                    })
                                                    .map_err(|error| format!("{error:?}"))
                                            });
                                    match next {
                                        Ok(Some(name)) => {
                                            if let Some(name) =
                                                scene_logic::transition::SceneName::new(&name)
                                            {
                                                self.pending_scene = Some(Self::request_scene(
                                                    ui.ctx(),
                                                    document.root(),
                                                    name,
                                                    Self::texture_pool(&self.assets),
                                                ));
                                                ui.ctx().request_repaint();
                                            }
                                        }
                                        Ok(None) => {}
                                        Err(error) => *status = error,
                                    }
                                }
                            }
                        }
                    }
                } else if self.pointer.active_press().is_some() {
                    self.pointer.move_over(0, context, top);
                }
            }
            return;
        }
        self.camera.draw_grid(&painter, response.rect, view);
        let (scroll_frame_active, scroll_frame_changed) = self.frame_drag.show(
            ui,
            scroll::FrameDragInput {
                response: &response,
                painter: &painter,
                view,
                groups: &prepared.scroll_groups,
                enabled: self.move_scroll_frames,
                camera: &self.camera,
            },
            &mut value,
        );
        let (handle_active, handle_changed) = self
            .selected
            .as_ref()
            .and_then(|reference| {
                if scroll_frame_active || reference.parts().0 == scene_logic::edit::Kind::Background
                {
                    return None;
                }
                let asset = assets.get(reference)?;
                let transform = *prepared.matrices.get(reference)?;
                let record = scene::record(&mut value, reference, &prepared.layout)?;
                Some(self.handles.show(
                    ui,
                    handles::Frame {
                        reference,
                        bounds: asset.local_bounds,
                        transform,
                        view,
                        response: &response,
                        painter: &painter,
                    },
                    record,
                    status,
                ))
            })
            .unwrap_or_default();
        if handle_active || scroll_frame_active {
            self.drag_origins.clear();
            self.drag_start = None;
        }
        self.dragging = (handle_active || scroll_frame_active)
            && ui.input(|input| input.pointer.primary_down());
        if !handle_active
            && !scroll_frame_active
            && (response.clicked()
                || response.drag_started_by(egui::PointerButton::Primary)
                || response.secondary_clicked())
            && let Some(point) = response.interact_pointer_pos()
        {
            let starting_drag = response.drag_started_by(egui::PointerButton::Primary);
            let start = if starting_drag {
                ui.input(|input| input.pointer.press_origin())
                    .unwrap_or(point)
            } else {
                point
            };
            let local = start - response.rect.min;
            let hit = frame
                .frontmost_visual_path(view, &[[f64::from(local.x), f64::from(local.y)]])
                .cloned();
            if hit.is_none() && response.drag_started_by(egui::PointerButton::Primary) {
                if !ui.input(|input| input.modifiers.command || input.modifiers.shift) {
                    self.selected_roots.clear();
                    self.selected = None;
                }
                self.marquee_start = Some(start);
                self.drag_origins.clear();
                self.drag_start = None;
            } else {
                let preserve = (response.secondary_clicked() || response.drag_started())
                    && hit
                        .as_ref()
                        .is_some_and(|reference| self.selected_roots.contains(reference));
                let extend = response.clicked()
                    && ui.input(|input| input.modifiers.command || input.modifiers.shift);
                self.selected = hit;
                if !preserve && !extend {
                    self.selected_roots.clear();
                }
                if let Some(reference) = &self.selected
                    && prepared.layout.nodes[reference].owner.is_none()
                    && prepared.layout.layers.contains(reference)
                {
                    if extend && self.selected_roots.contains(reference) {
                        self.selected_roots.remove(reference);
                        self.selected = self.selected_roots.last().cloned();
                    } else {
                        self.selected_roots.insert(reference.clone());
                    }
                }
                self.drag_origins.clear();
                self.drag_start = starting_drag.then_some(start);
                let mut targets = self.selected_roots.clone();
                if let Some(reference) = &self.selected {
                    targets.insert(reference.clone());
                }
                for reference in targets
                    .into_iter()
                    .filter(|reference| visible.contains(reference.as_str()))
                {
                    if let Some(position) = scene::record(&mut value, &reference, &prepared.layout)
                        .and_then(|record| Some([record["px"].as_f64()?, record["py"].as_f64()?]))
                    {
                        self.drag_origins.insert(reference, position);
                    }
                }
            }
        }
        if let Some(start) = self.marquee_start
            && let Some(end) = ui.input(|input| input.pointer.interact_pos())
        {
            let rectangle = egui::Rect::from_two_pos(start, end);
            painter.rect_stroke(
                rectangle,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE),
                egui::StrokeKind::Inside,
            );
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                let near = rectangle.min - response.rect.min;
                let far = rectangle.max - response.rect.min;
                for reference in &prepared.layout.layers {
                    if !visible.contains(reference.as_str())
                        || prepared.layout.nodes[reference].owner.is_some()
                    {
                        continue;
                    }
                    let Some(asset) = assets.get(reference) else {
                        continue;
                    };
                    let Some(transform) = prepared.matrices.get(reference) else {
                        continue;
                    };
                    let mut placement = scene_logic::drawing::Placement {
                        draw: *transform,
                        input: *transform,
                        local_bounds: asset.local_bounds,
                        scroll_clip: None,
                        visible: true,
                        enabled: asset.enabled,
                    };
                    if let Some((name, group)) = prepared
                        .scroll_groups
                        .iter()
                        .find(|(_, group)| group.members.contains(&reference.as_str()))
                    {
                        let offset = positions
                            .get(name)
                            .map_or([0.0; 2], |position| position.offset());
                        let Some(placed) = group.viewport.place(placement, offset) else {
                            continue;
                        };
                        placement = placed;
                    }
                    let Some((draw, _)) = placement.draw_on_surface(view) else {
                        continue;
                    };
                    let mut bounds = scene_logic::drawing::ContentBounds::default();
                    if bounds
                        .include_transformed(placement.local_bounds, draw)
                        .is_err()
                    {
                        continue;
                    }
                    if let Ok(Some(rect)) = bounds.rect()
                        && tools_core::editor_camera::marquee_intersects(
                            [f64::from(near.x), f64::from(near.y)],
                            [f64::from(far.x), f64::from(far.y)],
                            rect.origin,
                            rect.size,
                        )
                    {
                        self.selected_roots.insert(reference.clone());
                        self.selected = Some(reference.clone());
                    }
                }
                self.marquee_start = None;
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.marquee_start = None;
        }
        self.selected_roots
            .retain(|reference| prepared.layout.nodes.contains_key(reference));
        ui.horizontal(|ui| {
            ui.strong("レイヤー");
            ui.label(format!("{}件選択", self.selected_roots.len()));
        });
        crate::list_ui::search(
            ui,
            "scene-layer-search",
            &mut self.layer_search,
            "レイヤー名を検索",
            std::mem::take(&mut self.focus_layer_search),
            false,
        );
        let search = crate::list_ui::SearchQuery::new(&self.layer_search);
        let layers = prepared
            .layout
            .layers
            .iter()
            .collect::<std::collections::BTreeSet<_>>();
        let references = prepared
            .layout
            .layers
            .iter()
            .rev()
            .chain(
                prepared
                    .layout
                    .nodes
                    .keys()
                    .filter(|reference| !layers.contains(reference)),
            )
            .filter(|reference| search.matches(reference.as_str()))
            .collect::<Vec<_>>();
        let mut layer_menu = None;
        let mut layer_target = None;
        egui::ScrollArea::vertical()
            .id_salt("scene-layers")
            .max_height((ui.available_height() - 66.0).max(32.0))
            .show_rows(ui, 26.0, references.len(), |ui, range| {
                for &reference in &references[range] {
                    let root = prepared.layout.nodes[reference].owner.is_none()
                        && prepared.layout.layers.contains(reference);
                    let (kind, name) = reference.parts();
                    let selected = self.selected.as_ref() == Some(reference)
                        || self.selected_roots.contains(reference);
                    let layer = ui
                        .horizontal(|ui| {
                            let shown = visible.contains(reference.as_str());
                            if ui
                                .add_sized(
                                    [36.0, 26.0],
                                    egui::Button::new(if shown { "表示" } else { "非表示" }),
                                )
                                .clicked()
                            {
                                self.editor_visibility
                                    .insert(reference.as_str().to_owned(), !shown);
                            }
                            ui.add_sized(
                                [ui.available_width(), 26.0],
                                egui::Button::new(format!(
                                    "{}{}  {name}",
                                    if root { "" } else { "  " },
                                    kind_label(kind)
                                ))
                                .selected(selected)
                                .sense(if root && search.is_empty() {
                                    egui::Sense::click_and_drag()
                                } else {
                                    egui::Sense::click()
                                })
                                .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .on_hover_text(reference.as_str())
                        })
                        .inner;
                    if layer.has_focus() {
                        shortcuts::lock_arrow_focus(ui.ctx(), layer.id);
                    }
                    if root
                        && search.is_empty()
                        && layer.drag_started_by(egui::PointerButton::Primary)
                    {
                        self.layer_drag = Some(reference.clone());
                    }
                    if root
                        && self.layer_drag.is_some()
                        && ui
                            .input(|input| input.pointer.interact_pos())
                            .is_some_and(|point| layer.rect.contains(point))
                    {
                        layer_target = Some(reference.clone());
                        ui.painter().rect_stroke(
                            layer.rect,
                            0.0,
                            egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if layer.secondary_clicked() || layer.context_menu_opened() {
                        layer_menu = Some(layer.clone());
                    }
                    if layer.clicked() || layer.secondary_clicked() {
                        layer.request_focus();
                        shortcuts::lock_arrow_focus(ui.ctx(), layer.id);
                        self.layer_focus = Some(layer.id);
                        if layer.secondary_clicked() && self.selected_roots.contains(reference) {
                            self.selected = Some(reference.clone());
                        } else if root
                            && layer.clicked()
                            && ui.input(|input| input.modifiers.shift)
                            && let Some(anchor) = self.layer_anchor.as_ref().and_then(|anchor| {
                                references.iter().position(|reference| *reference == anchor)
                            })
                            && let Some(index) =
                                references.iter().position(|entry| *entry == reference)
                        {
                            if !ui.input(|input| input.modifiers.command) {
                                self.selected_roots.clear();
                            }
                            self.selected_roots.extend(
                                references[anchor.min(index)..=anchor.max(index)]
                                    .iter()
                                    .filter(|reference| {
                                        prepared.layout.nodes[**reference].owner.is_none()
                                            && prepared.layout.layers.contains(reference)
                                    })
                                    .map(|reference| (*reference).clone()),
                            );
                            self.selected = Some(reference.clone());
                        } else if root
                            && layer.clicked()
                            && ui.input(|input| input.modifiers.command)
                        {
                            if !self.selected_roots.remove(reference) {
                                self.selected_roots.insert(reference.clone());
                            }
                            self.selected = self.selected_roots.last().cloned();
                            self.layer_anchor = Some(reference.clone());
                        } else {
                            self.selected_roots.clear();
                            if root {
                                self.selected_roots.insert(reference.clone());
                            }
                            self.selected = Some(reference.clone());
                            self.layer_anchor = Some(reference.clone());
                        }
                        if root && layer.double_clicked() && self.selected_roots.len() == 1 {
                            self.rename = name.to_owned();
                            self.rename_open = true;
                        }
                        self.drag_origins.clear();
                    }
                }
            });
        let mut changed = handle_changed || scroll_frame_changed;
        if !ui.input(|input| input.pointer.primary_down())
            && let Some(from) = self.layer_drag.take()
            && let Some(to) = layer_target
            && from != to
        {
            match groups::reorder_layer(&scene, &value, &from, &to) {
                Ok(next) => {
                    value = next;
                    changed = true;
                    self.selected = Some(from.clone());
                    self.selected_roots = std::collections::BTreeSet::from([from]);
                }
                Err(error) => *status = error,
            }
        }
        let shortcuts = self.workspace_focused(ui.ctx())
            && !self.modal_open()
            && !self.preview
            && !response.context_menu_opened()
            && layer_menu.is_none();
        let select_all =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
        let (copy, paste) = if shortcuts {
            shortcuts::clipboard_events(ui)
        } else {
            (false, false)
        };
        let delete = shortcuts
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });
        let focus = ui.ctx().memory(|memory| memory.focused());
        let nudge_selection: Vec<_> = if self.selected_roots.is_empty() {
            self.selected.iter().cloned().collect()
        } else {
            self.selected_roots.iter().cloned().collect()
        };
        if self
            .nudge_session
            .as_ref()
            .is_some_and(|(key, id, selection)| {
                !shortcuts
                    || focus != Some(*id)
                    || selection != &nudge_selection
                    || !ui.input(|input| input.key_down(*key))
            })
        {
            self.nudge_session = None;
        }
        if shortcuts
            && let Some((key, repeat, result)) = shortcuts::nudge(
                ui,
                &value,
                &prepared.layout,
                &self.selected_roots,
                self.selected.as_ref(),
                &visible,
            )
        {
            let continuing =
                self.nudge_session
                    .as_ref()
                    .is_some_and(|(previous, id, selection)| {
                        *previous == key && Some(*id) == focus && selection == &nudge_selection
                    });
            if !repeat || continuing {
                match result {
                    Ok(next) => {
                        value = next;
                        changed = true;
                        self.nudge_repeat = repeat && continuing;
                        self.nudge_session = focus.map(|id| (key, id, nudge_selection));
                    }
                    Err(error) => *status = error,
                }
            }
        }
        let duplicate =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D));
        if duplicate && !self.selected_roots.is_empty() {
            match clipboard::Clipboard::capture(&scene, &self.selected_roots)
                .and_then(|mut clipboard| clipboard.paste(&scene))
                .and_then(|(next, selection)| Ok((scene::edited_value(&value, next)?, selection)))
            {
                Ok((next, selection)) => {
                    value = next;
                    self.selected = selection.last().cloned();
                    self.selected_roots = selection;
                    changed = true;
                    response.request_focus();
                }
                Err(error) => *status = error,
            }
        }
        ui.horizontal_wrapped(|ui| {
            let movable = self
                .selected_roots
                .iter()
                .chain(self.selected.iter())
                .any(|reference| {
                    visible.contains(reference.as_str())
                        && prepared.layout.nodes.get(reference).is_some_and(|node| {
                            node.data["px"].is_number() && node.data["py"].is_number()
                        })
                });
            for (label, direction) in [
                ("←", [-1.0, 0.0]),
                ("↑", [0.0, 1.0]),
                ("↓", [0.0, -1.0]),
                ("→", [1.0, 0.0]),
            ] {
                if ui
                    .add_enabled(movable, egui::Button::new(label))
                    .on_hover_text("1px移動（Shift併用で10px）")
                    .clicked()
                {
                    let references: Vec<_> = if self.selected_roots.is_empty() {
                        self.selected.iter().collect()
                    } else {
                        self.selected_roots.iter().collect()
                    };
                    let references: Vec<_> = references
                        .into_iter()
                        .filter(|reference| visible.contains(reference.as_str()))
                        .collect();
                    match shortcuts::move_assets(
                        &value,
                        &prepared.layout,
                        &references,
                        direction,
                        ui.input(|input| input.modifiers.shift),
                    ) {
                        Ok(next) => {
                            value = next;
                            changed = true;
                            response.request_focus();
                            shortcuts::lock_arrow_focus(ui.ctx(), response.id);
                        }
                        Err(error) => *status = error,
                    }
                }
            }
            if ui.button("全選択").clicked() || select_all {
                let listed = self
                    .layer_focus
                    .is_some_and(|id| ui.ctx().memory(|memory| memory.has_focus(id)));
                self.selected_roots = prepared
                    .layout
                    .layers
                    .iter()
                    .filter(|reference| prepared.layout.nodes[*reference].owner.is_none())
                    .filter(|reference| {
                        if listed {
                            references.contains(reference)
                        } else {
                            visible.contains(reference.as_str())
                        }
                    })
                    .cloned()
                    .collect();
                self.selected = self.selected_roots.last().cloned();
                response.request_focus();
            }
            if (ui
                .add_enabled(!self.selected_roots.is_empty(), egui::Button::new("コピー"))
                .clicked()
                || copy)
                && !self.selected_roots.is_empty()
            {
                match clipboard::Clipboard::capture(&scene, &self.selected_roots) {
                    Ok(clipboard) => {
                        self.clipboard = Some(clipboard);
                        // A nonempty system clipboard lets eframe deliver the native Paste event.
                        ui.ctx().copy_text(
                            self.selected_roots
                                .iter()
                                .map(AssetRef::as_str)
                                .collect::<Vec<_>>()
                                .join("\n"),
                        );
                        response.request_focus();
                    }
                    Err(error) => *status = error,
                }
            }
            if (ui
                .add_enabled(self.clipboard.is_some(), egui::Button::new("貼り付け"))
                .clicked()
                || paste)
                && let Some(clipboard) = self.clipboard.as_mut()
            {
                match clipboard.paste(&scene).and_then(|(next, selection)| {
                    Ok((scene::edited_value(&value, next)?, selection))
                }) {
                    Ok((next, selection)) => {
                        value = next;
                        self.selected = selection.last().cloned();
                        self.selected_roots = selection;
                        changed = true;
                        response.request_focus();
                    }
                    Err(error) => *status = error,
                }
            }
            if (ui
                .add_enabled(!self.selected_roots.is_empty(), egui::Button::new("削除"))
                .clicked()
                || delete)
                && !self.selected_roots.is_empty()
                && rfd::MessageDialog::new()
                    .set_title("配置要素の削除")
                    .set_description(format!(
                        "{}件の配置要素を削除しますか？",
                        self.selected_roots.len()
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                match scene
                    .delete_assets(
                        &self.selected_roots,
                        &groups::initial_choices(&value, &self.selected_roots),
                    )
                    .map_err(|error| format!("{error:?}"))
                    .and_then(|next| scene::edited_value(&value, next))
                {
                    Ok(next) => {
                        value = next;
                        self.selected = None;
                        self.selected_roots.clear();
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if let Some(reference) = self.selected.clone() {
            if shortcuts
                && self.selected_roots.len() <= 1
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
            {
                self.rename = reference.parts().1.to_owned();
                self.rename_open = true;
            }
            if self.rename_open {
                let response =
                    egui::Modal::new(egui::Id::new("scene-rename")).show(ui.ctx(), |ui| {
                        ui.heading("名前を変更");
                        ui.text_edit_singleline(&mut self.rename);
                        ui.button("適用").clicked()
                    });
                if response.inner {
                    match scene
                        .rename_asset(&reference, &self.rename)
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|next| scene::edited_value(&value, next))
                    {
                        Ok(next) => {
                            value = next;
                            changed = true;
                            self.rename_open = false;
                            self.selected = None;
                            self.selected_roots.clear();
                        }
                        Err(error) => *status = error,
                    }
                } else if response.should_close() {
                    self.rename_open = false;
                }
            }
        }
        if response.secondary_clicked()
            && let Some(point) = response.interact_pointer_pos()
        {
            let local = point - response.rect.min;
            // Scene origin is at the viewport center with an upward Y axis.
            self.create_position = Some([
                (f64::from(local.x) - view.center[0]) / view.scale,
                (view.center[1] - f64::from(local.y)) / view.scale,
            ]);
        }
        let menu_response = layer_menu.as_ref().unwrap_or(&response);
        menu_response.context_menu(|ui| {
            use scene_logic::edit::Kind;
            if layer_menu.is_none() {
                ui.menu_button("素材を追加", |ui| {
                    use creation::Mode;
                    for (label, index, mode) in [
                        ("画像を配置", 0, Mode::Normal),
                        ("画像をUVで配置", 0, Mode::Uv),
                        ("画像を等角投影で配置", 0, Mode::Isometric),
                        ("ボタンを配置", 1, Mode::Normal),
                        ("ボタンをUVで配置", 1, Mode::Uv),
                        ("トグルを配置", 2, Mode::Normal),
                        ("トグルをUVで配置", 2, Mode::Uv),
                        ("スライス画像を配置", 3, Mode::Normal),
                        ("アニメーションを配置", 4, Mode::Normal),
                        ("排他トグルを配置（個数指定）", 2, Mode::Exclusive),
                        ("BGMを登録", 6, Mode::Normal),
                        ("SEを登録", 7, Mode::Normal),
                    ] {
                        if ui.button(label).clicked() {
                            self.create_kind = index;
                            self.create_mode = mode;
                            self.create_group.clear();
                            self.create_path.clear();
                            self.create_name.clear();
                            self.create_key.clear();
                            self.create_sprite.clear();
                            self.add_open = true;
                            ui.close_menu();
                        }
                    }
                });
                if ui.button("スクロール範囲を設定").clicked() {
                    self.groups_open = true;
                    ui.close_menu();
                }
                if ui.button("背景を設定").clicked() {
                    self.create_kind = 5;
                    self.create_mode = creation::Mode::Normal;
                    self.create_path.clear();
                    self.create_name.clear();
                    self.create_key.clear();
                    self.create_sprite.clear();
                    self.add_open = true;
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        scene.assets.background.contains_key("main"),
                        egui::Button::new("背景全体ボタン"),
                    )
                    .clicked()
                {
                    self.background_editor.request_open();
                    ui.close_menu();
                }
            }
            if ui
                .add_enabled(self.clipboard.is_some(), egui::Button::new("貼り付け"))
                .clicked()
                && let Some(clipboard) = self.clipboard.as_mut()
            {
                match clipboard.paste(&scene).and_then(|(next, selection)| {
                    Ok((scene::edited_value(&value, next)?, selection))
                }) {
                    Ok((next, selection)) => {
                        value = next;
                        self.selected = selection.last().cloned();
                        self.selected_roots = selection;
                        changed = true;
                        response.request_focus();
                    }
                    Err(error) => *status = error,
                }
                ui.close_menu();
            }
            let selection = if self.selected_roots.is_empty() {
                self.selected
                    .iter()
                    .filter(|reference| prepared.layout.layers.contains(reference))
                    .cloned()
                    .collect()
            } else {
                self.selected_roots.clone()
            };
            if selection.is_empty() {
                return;
            }
            ui.label(format!("{}件選択中", selection.len()));
            if !self.selected_roots.is_empty()
                && selection
                    .iter()
                    .all(|reference| reference.parts().0 == Kind::Toggle)
                && ui.button("排他トグル設定").clicked()
            {
                self.group_panel.select_toggles(&scene, &selection);
                self.groups_open = true;
                ui.close_menu();
            }
            if ui.button("名前をコピー（文字列）").clicked() {
                ui.ctx().copy_text(
                    selection
                        .iter()
                        .map(|reference| reference.parts().1)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                ui.close_menu();
            }
            if ui.button("参照名をコピー（文字列）").clicked() {
                ui.ctx().copy_text(
                    selection
                        .iter()
                        .map(AssetRef::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                ui.close_menu();
            }
            ui.separator();
            if ui
                .add_enabled(!self.selected_roots.is_empty(), egui::Button::new("コピー"))
                .clicked()
            {
                match clipboard::Clipboard::capture(&scene, &self.selected_roots) {
                    Ok(clipboard) => {
                        self.clipboard = Some(clipboard);
                        // A nonempty system clipboard lets eframe deliver the native Paste event.
                        ui.ctx().copy_text(
                            self.selected_roots
                                .iter()
                                .map(AssetRef::as_str)
                                .collect::<Vec<_>>()
                                .join("\n"),
                        );
                        response.request_focus();
                    }
                    Err(error) => *status = error,
                }
                ui.close_menu();
            }
            if selection.len() == 1
                && let Some(reference) = &self.selected
                && ui.button("名前を変更").clicked()
            {
                self.rename = reference.parts().1.to_owned();
                self.rename_open = true;
                ui.close_menu();
            }
            if selection.len() == 1
                && let Some(reference) = &self.selected
                && let Some(node) = prepared.layout.nodes.get(reference)
            {
                let kind = reference.parts().0;
                let mut slots = Vec::new();
                material_picker::source_slots(node.data, "", &mut slots);
                if ui
                    .add_enabled(
                        !slots.is_empty(),
                        egui::Button::new("素材情報をコピー（文字列）"),
                    )
                    .clicked()
                {
                    let mut details = Vec::new();
                    for slot in &slots {
                        if let Some(source) = node.data.pointer(slot) {
                            for (label, field) in [
                                ("パス", &source["file"]),
                                ("plist", &source["source"]["plist"]),
                                ("スプライトキー", &source["source"]["sprite"]),
                                ("モーションキー", &source["key"]),
                            ] {
                                if let Some(text) = field.as_str() {
                                    details.push(format!("{slot} {label}: {text}"));
                                }
                            }
                        }
                    }
                    for (index, label) in node.data["texts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        if let Some(font) = label["font"].as_str() {
                            details.push(format!("テキスト {} フォント: {font}", index + 1));
                        }
                    }
                    ui.ctx().copy_text(details.join("\n"));
                    ui.close_menu();
                }
                if matches!(
                    kind,
                    Kind::Image | Kind::Button | Kind::Toggle | Kind::Window
                ) && ui.button("素材・UVを編集").clicked()
                {
                    self.source_editor.request_open();
                    ui.close_menu();
                }
                if let Some((next, selected)) =
                    conversion::show(ui, document.root(), &scene, reference, &value, status)
                {
                    value = next;
                    self.selected_roots = std::collections::BTreeSet::from([selected.clone()]);
                    self.selected = Some(selected);
                    changed = true;
                    ui.close_menu();
                    return;
                }
                let shown = visible.contains(reference.as_str());
                if ui
                    .button(if shown {
                        "編集画面で非表示"
                    } else {
                        "編集画面で表示"
                    })
                    .clicked()
                {
                    self.editor_visibility
                        .insert(reference.as_str().to_owned(), !shown);
                    ui.close_menu();
                }
                if let Some(next) = groups::layer_controls(ui, &scene, &value, reference) {
                    match next {
                        Ok(next) => {
                            value = next;
                            changed = true;
                        }
                        Err(error) => *status = error,
                    }
                    ui.close_menu();
                    return;
                }
                if !matches!(kind, Kind::Background | Kind::Bgm | Kind::Se) {
                    for (label, key) in [("左右反転", "flip_x"), ("上下反転", "flip_y")] {
                        if ui.button(label).clicked()
                            && let Some(record) =
                                scene::record(&mut value, reference, &prepared.layout)
                        {
                            record[key] =
                                serde_json::json!(!record[key].as_bool().unwrap_or(false));
                            changed = true;
                            ui.close_menu();
                        }
                    }
                }
                if !matches!(kind, Kind::Background | Kind::Bgm | Kind::Se)
                    && ui.button("テキストを編集").clicked()
                {
                    self.text_editor.request_open();
                    ui.close_menu();
                }
                if matches!(kind, Kind::Image | Kind::Button | Kind::Toggle) {
                    ui.menu_button("UV編集", |ui| {
                        self.uv_editor
                            .request_menu(ui, node.data, kind == Kind::Image)
                    });
                }
                if kind == Kind::Window
                    && ui.button("スライス画像の分割線・完成プレビュー").clicked()
                {
                    self.window_editor.request_open();
                    ui.close_menu();
                }
                if kind == Kind::Button && ui.button("シーン遷移を編集").clicked() {
                    self.transition_editor.request_open();
                    ui.close_menu();
                }
                if matches!(kind, Kind::Button | Kind::Toggle)
                    && node.owner.is_none()
                    && ui.button("動作・イベントを編集").clicked()
                {
                    self.event_editor.request_open();
                    ui.close_menu();
                }
            }
            if ui
                .add_enabled(!self.selected_roots.is_empty(), egui::Button::new("複製"))
                .clicked()
            {
                match clipboard::Clipboard::capture(&scene, &self.selected_roots)
                    .and_then(|mut clipboard| clipboard.paste(&scene))
                    .and_then(|(next, selection)| {
                        Ok((scene::edited_value(&value, next)?, selection))
                    }) {
                    Ok((next, selection)) => {
                        value = next;
                        self.selected = selection.last().cloned();
                        self.selected_roots = selection;
                        changed = true;
                        response.request_focus();
                    }
                    Err(error) => *status = error,
                }
                ui.close_menu();
            }
            if ui.button("削除").clicked() {
                match scene
                    .delete_assets(&selection, &groups::initial_choices(&value, &selection))
                    .map_err(|error| format!("{error:?}"))
                    .and_then(|next| scene::edited_value(&value, next))
                {
                    Ok(next) => {
                        value = next;
                        self.selected = None;
                        self.selected_roots.clear();
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
                ui.close_menu();
            }
        });
        if !handle_active
            && !scroll_frame_active
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
            && !self.drag_origins.is_empty()
            && let Some(start) = self.drag_start
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            self.dragging = !response.drag_stopped_by(egui::PointerButton::Primary);
            let delta = point - start;
            // Scene displacement = total CSS movement from the press origin / viewport scale, with the upward Y axis.
            let mut delta = [
                f64::from(delta.x) / view.scale,
                -f64::from(delta.y) / view.scale,
            ];
            if let Some(reference) = &self.selected
                && let Some(origin) = self.drag_origins.get(reference)
                && let Some(extent) = camera::extent(reference, &prepared, &assets)
            {
                let peers = prepared
                    .layout
                    .layers
                    .iter()
                    .filter(|peer| {
                        !self.drag_origins.contains_key(*peer)
                            && visible.contains(peer.as_str())
                            && prepared.layout.nodes[*peer].owner.is_none()
                    })
                    .filter_map(|peer| {
                        let record = prepared.layout.nodes[peer].data;
                        Some((
                            [record["px"].as_f64()?, record["py"].as_f64()?],
                            camera::extent(peer, &prepared, &assets)?,
                        ))
                    })
                    .collect::<Vec<_>>();
                let [x, y, guide_x, guide_y] = self.camera.snap_position(
                    [origin[0] + delta[0], origin[1] + delta[1]],
                    extent,
                    &peers,
                );
                delta = [x - origin[0], y - origin[1]];
                let stroke = egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE);
                if guide_x.is_finite() {
                    let x = response.rect.min.x + (view.center[0] + guide_x * view.scale) as f32;
                    painter.line_segment(
                        [
                            egui::pos2(x, response.rect.top()),
                            egui::pos2(x, response.rect.bottom()),
                        ],
                        stroke,
                    );
                }
                if guide_y.is_finite() {
                    let y = response.rect.min.y + (view.center[1] - guide_y * view.scale) as f32;
                    painter.line_segment(
                        [
                            egui::pos2(response.rect.left(), y),
                            egui::pos2(response.rect.right(), y),
                        ],
                        stroke,
                    );
                }
            }
            let mut moved = value.clone();
            let result = (|| -> Result<(), String> {
                for (reference, origin) in &self.drag_origins {
                    let record = scene::record(&mut moved, reference, &prepared.layout)
                        .ok_or("Selected asset disappeared")?;
                    // Every selected asset moves by the same snapped displacement.
                    scene::move_asset(record, [origin[0] + delta[0], origin[1] + delta[1]])?;
                }
                Ok(())
            })();
            match result {
                Ok(()) => {
                    value = moved;
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag_start = None;
            self.drag_origins.clear();
        }
        right.horizontal_wrapped(|ui| {
            ui.strong("プレビュー");
            self.playback.controls(ui, &mut self.pointer);
            if ui.button("初期状態").clicked() {
                self.preview_on = prepared.initial_on.clone();
                self.preview_groups.clear();
                self.pointer.cancel();
                self.preview_scroll = Default::default();
                self.playback.restart(ui.input(|input| input.time));
                self.overlays.reset(ui.ctx());
            }
            if ui.button("表示状態を反映").clicked()
                && let Some(graph) = &graph
            {
                let on = self.preview_on.iter().map(String::as_str).collect();
                let overrides = self
                    .preview_groups
                    .iter()
                    .map(|(name, visible)| (name.as_str(), *visible))
                    .collect();
                let shown = graph.visibility(&on, &overrides);
                self.editor_visibility = prepared
                    .layout
                    .draw_order()
                    .map(|reference| {
                        (
                            reference.as_str().to_owned(),
                            shown.nodes.contains(reference.as_str()),
                        )
                    })
                    .collect();
                self.sync_preview_visibility = false;
            }
        });
        let preview_width = right.available_width().max(1.0);
        let preview_height =
            (preview_width * 9.0 / 16.0).min((right.available_height() * 0.45).max(1.0));
        let (preview_rect, _) = right.allocate_exact_size(
            egui::vec2(preview_width, preview_height),
            egui::Sense::hover(),
        );
        let mut preview_ui = right.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-interactive-preview")
                .max_rect(preview_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        preview_ui.set_clip_rect(preview_rect);
        let editor_focus = self.workspace_id;
        std::mem::swap(&mut self.scroll, &mut self.preview_scroll);
        std::mem::swap(&mut self.gpu_texture, &mut self.preview_gpu_texture);
        self.preview = true;
        self.show_scene(&mut preview_ui, document, status, false, true);
        self.preview = false;
        std::mem::swap(&mut self.scroll, &mut self.preview_scroll);
        std::mem::swap(&mut self.gpu_texture, &mut self.preview_gpu_texture);
        self.workspace_id = editor_focus;
        right.separator();
        right.strong("詳細設定");
        egui::ScrollArea::vertical()
            .id_salt("scene-inspector")
            .show(&mut right, |ui| {
                if let Some(reference) = self.selected.clone() {
                    ui.label(egui::RichText::new(reference.as_str()).strong());
                    if !changed
                        && let Some(result) = groups::layer_controls(ui, &scene, &value, &reference)
                    {
                        match result {
                            Ok(next) => {
                                value = next;
                                changed = true;
                            }
                            Err(error) => *status = error,
                        }
                    }
                    if !changed
                        && let Some((next, selected)) = conversion::show(
                            ui,
                            document.root(),
                            &scene,
                            &reference,
                            &value,
                            status,
                        )
                    {
                        value = next;
                        self.selected_roots = std::collections::BTreeSet::from([selected.clone()]);
                        self.selected = Some(selected);
                        changed = true;
                        return;
                    }
                    if !changed
                        && let Some(next) = self.event_editor.show(
                            ui,
                            document.root(),
                            &scene,
                            &value,
                            &reference,
                            status,
                        )
                    {
                        value = next;
                        changed = true;
                        return;
                    }
                } else {
                    ui.label("キャンバスまたはレイヤーから要素を選択してください。");
                }
                if let Some(record) = self
                    .selected
                    .as_ref()
                    .and_then(|reference| scene::record(&mut value, reference, &prepared.layout))
                {
                    changed |= inspector::inspector(
                        ui,
                        record,
                        self.selected.as_ref().is_some_and(|reference| {
                            reference.parts().0 == scene_logic::edit::Kind::Image
                        }),
                        status,
                    );
                    if let Some(kind) = self.selected.as_ref().map(|reference| reference.parts().0)
                    {
                        changed |= self.replace_material(ui, document.root(), record, kind, status);
                        if kind == scene_logic::edit::Kind::Button {
                            changed |=
                                self.transition_editor
                                    .show(ui, document.root(), record, status);
                        }
                        if !matches!(
                            kind,
                            scene_logic::edit::Kind::Background
                                | scene_logic::edit::Kind::Bgm
                                | scene_logic::edit::Kind::Se
                        ) {
                            changed |= self.text_editor.show(ui, document.root(), record, status);
                        }
                    }
                    if let Some(reference) = self.selected.as_ref() {
                        changed |=
                            self.source_editor
                                .show(ui, document.root(), reference, record, status);
                    }
                    if let Some(reference) = self.selected.as_ref()
                        && reference.parts().0 == scene_logic::edit::Kind::Window
                    {
                        changed |=
                            self.window_editor
                                .show(ui, document.root(), reference, record, status);
                    }
                    changed |= self.uv_editor.show(
                        ui,
                        document.root(),
                        record,
                        self.selected
                            .as_ref()
                            .is_some_and(|r| r.parts().0 == scene_logic::edit::Kind::Image),
                        status,
                    );
                    ui.collapsing("詳細プロパティ（JSON）", |ui| {
                        changed |= crate::json_editor::show(
                            ui,
                            record,
                            ui.id().with("asset-property-tree"),
                        );
                    });
                }
                if !self.error.is_empty() {
                    ui.collapsing("素材の読み込みエラー", |ui| {
                        ui.label(&self.error);
                    });
                }
            });
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
    }
}
