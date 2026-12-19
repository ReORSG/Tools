mod actions;
mod audio;
mod background_editor;
mod camera;
mod clipboard;
mod conversion;
mod creation;
mod details;
mod event_editor;
mod layers;
mod session;
mod toolbar;
mod workspace;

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
    editing: actions::Editing,
    workspace_id: Option<egui::Id>,
    audio: audio::AudioPanel,
    source: String,
    file: String,
    root: std::path::PathBuf,
    assets: BTreeMap<AssetRef, Ready>,
    labels: BTreeMap<AssetRef, Vec<Option<LabelTexture>>>,
    label_keys: BTreeMap<AssetRef, Value>,
    import_scene: import_scene::ImportScene,
    error: String,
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
    audio_open: bool,
    sync_preview_visibility: bool,
    move_scroll_frames: bool,
    frame_drag: scroll::FrameDrag,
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
        self.editing.layers.focus_layer_search = true;
    }

    pub fn stop_audio(&mut self) {
        self.import_scene = Default::default();
        self.editing.uv_editor = Default::default();
        self.editing.source_editor = Default::default();
        self.editing.window_editor = Default::default();
        self.editing.background_editor = Default::default();
        self.editing.transition_editor = Default::default();
        self.editing.text_editor = Default::default();
        self.editing.event_editor = Default::default();
        self.editing.create_picker.close();
        self.replace_picker.close();
        self.editing.layers.rename_open = false;
        self.editing.add_open = false;
        self.editing.groups_open = false;
        self.audio_open = false;
        self.workspace_id = None;
        self.editing.layers.clear_focus();
        self.audio.stop();
        self.destination = None;
        self.pending_scene = None;
        self.overlays = Default::default();
        self.preview_origin = None;
        self.editing.clipboard = None;
        self.editing.layers.selected_roots.clear();
        self.history_start = None;
        self.nudge_session = None;
        self.nudge_repeat = false;
        self.drag_start = None;
        self.editing.layers.drag_origins.clear();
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
        self.editing.uv_editor.active()
            || self.editing.source_editor.active()
            || self.editing.window_editor.active()
            || self.editing.background_editor.active()
            || self.editing.transition_editor.active()
            || self.editing.text_editor.active()
            || self.editing.event_editor.active()
            || self.import_scene.active()
            || self.editing.layers.rename_open
            || self.editing.create_picker.active()
            || self.replace_picker.active()
            || self.editing.add_open
            || self.editing.groups_open
            || self.audio_open
    }
    pub fn workspace_focused(&self, ctx: &egui::Context) -> bool {
        [self.workspace_id, self.editing.layers.layer_focus]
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
            self.editing.uv_editor = Default::default();
            self.editing.source_editor = Default::default();
            self.editing.window_editor = Default::default();
            self.editing.background_editor = Default::default();
            self.editing.transition_editor = Default::default();
            self.editing.text_editor = Default::default();
            self.editing.event_editor = Default::default();
            self.editing.create_picker.close();
            self.replace_picker.close();
            self.replace_target = None;
            self.editing.create_path.clear();
            self.editing.create_name.clear();
            self.editing.layers.rename_open = false;
            self.workspace_id = None;
            self.editing.layers.clear_focus();
            self.editing.layers.editor_visibility.clear();
            self.sync_preview_visibility = false;
            self.move_scroll_frames = false;
            self.frame_drag = Default::default();
            self.editing.layers.layer_drag = None;
            self.preview_scroll = Default::default();
            self.playback = Default::default();
            self.entering_preview_scene = true;
            self.editing.layers.layer_search.clear();
            if self
                .preview_origin
                .as_ref()
                .is_some_and(|previous| previous.0 != origin.0)
            {
                self.editing.clipboard = None;
            }
            self.editing.layers.selected_roots.clear();
            self.history_start = None;
            self.nudge_session = None;
            self.drag_start = None;
            self.editing.layers.drag_origins.clear();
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
        let Some((mut value, scene)) = self.open_draft(ui, document, status) else {
            return;
        };
        self.audio.poll(ui);
        let update = if embedded {
            toolbar::ToolbarUpdate::default()
        } else {
            let Some(update) = self.toolbar(ui, document, status, destination, &scene, &mut value)
            else {
                return;
            };
            update
        };

        let Some(prepared) = self.prepare_view(ui, document, status, &scene, update) else {
            return;
        };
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
            for (name, shown) in &self.editing.layers.editor_visibility {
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
                            self.assets.insert(
                                reference.clone(),
                                session::placeholder(ui.ctx(), &prepared, reference),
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
        let (mut left, mut right) = self.panes(ui, embedded);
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
            .editing
            .layers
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
            self.editing.layers.drag_origins.clear();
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
                    self.editing.layers.selected_roots.clear();
                    self.editing.layers.selected = None;
                }
                self.marquee_start = Some(start);
                self.editing.layers.drag_origins.clear();
                self.drag_start = None;
            } else {
                let preserve = (response.secondary_clicked() || response.drag_started())
                    && hit.as_ref().is_some_and(|reference| {
                        self.editing.layers.selected_roots.contains(reference)
                    });
                let extend = response.clicked()
                    && ui.input(|input| input.modifiers.command || input.modifiers.shift);
                self.editing.layers.selected = hit;
                if !preserve && !extend {
                    self.editing.layers.selected_roots.clear();
                }
                if let Some(reference) = &self.editing.layers.selected
                    && prepared.layout.nodes[reference].owner.is_none()
                    && prepared.layout.layers.contains(reference)
                {
                    if extend && self.editing.layers.selected_roots.contains(reference) {
                        self.editing.layers.selected_roots.remove(reference);
                        self.editing.layers.selected =
                            self.editing.layers.selected_roots.last().cloned();
                    } else {
                        self.editing.layers.selected_roots.insert(reference.clone());
                    }
                }
                self.editing.layers.drag_origins.clear();
                self.drag_start = starting_drag.then_some(start);
                let mut targets = self.editing.layers.selected_roots.clone();
                if let Some(reference) = &self.editing.layers.selected {
                    targets.insert(reference.clone());
                }
                for reference in targets
                    .into_iter()
                    .filter(|reference| visible.contains(reference.as_str()))
                {
                    if let Some(position) = scene::record(&mut value, &reference, &prepared.layout)
                        .and_then(|record| Some([record["px"].as_f64()?, record["py"].as_f64()?]))
                    {
                        self.editing.layers.drag_origins.insert(reference, position);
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
                        self.editing.layers.selected_roots.insert(reference.clone());
                        self.editing.layers.selected = Some(reference.clone());
                    }
                }
                self.marquee_start = None;
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.marquee_start = None;
        }

        let layers::Interaction {
            layer_target,
            layer_menu,
            references,
        } = self.editing.layers.show(ui, &prepared, &visible);
        let mut changed = handle_changed || scroll_frame_changed;
        if !ui.input(|input| input.pointer.primary_down())
            && let Some(from) = self.editing.layers.layer_drag.take()
            && let Some(to) = layer_target
            && from != to
        {
            match groups::reorder_layer(&scene, &value, &from, &to) {
                Ok(next) => {
                    value = next;
                    changed = true;
                    self.editing.layers.selected = Some(from.clone());
                    self.editing.layers.selected_roots = std::collections::BTreeSet::from([from]);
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
        let nudge_selection: Vec<_> = if self.editing.layers.selected_roots.is_empty() {
            self.editing.layers.selected.iter().cloned().collect()
        } else {
            self.editing.layers.selected_roots.iter().cloned().collect()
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
                &self.editing.layers.selected_roots,
                self.editing.layers.selected.as_ref(),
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

        let mut draft = details::Draft { value, changed };
        let mut actions = actions::Actions {
            editor: &mut self.editing,
            scene: &scene,
            prepared: &prepared,
            visible: &visible,
            response: &response,
            draft: &mut draft,
            status,
        };
        if duplicate && !actions.editor.layers.selected_roots.is_empty() {
            actions.duplicate();
        }
        actions.bar(
            ui,
            &references,
            actions::Keys {
                select_all,
                copy,
                paste,
                delete,
            },
        );
        actions.rename(ui, shortcuts);
        actions.context_menu(layer_menu.as_ref(), view, document);
        let details::Draft {
            mut value,
            mut changed,
        } = draft;
        if !handle_active
            && !scroll_frame_active
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
            && !self.editing.layers.drag_origins.is_empty()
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
            if let Some(reference) = &self.editing.layers.selected
                && let Some(origin) = self.editing.layers.drag_origins.get(reference)
                && let Some(extent) = camera::extent(reference, &prepared, &assets)
            {
                let peers = prepared
                    .layout
                    .layers
                    .iter()
                    .filter(|peer| {
                        !self.editing.layers.drag_origins.contains_key(*peer)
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
                for (reference, origin) in &self.editing.layers.drag_origins {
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
            self.editing.layers.drag_origins.clear();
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
                self.editing.layers.editor_visibility = prepared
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
        self.details(
            &mut right,
            document,
            status,
            &scene,
            &prepared,
            details::Draft { value, changed },
        );
    }
}
