mod audio;
mod camera;
mod clipboard;
mod conversion;
mod creation;

mod groups;
mod handles;
mod inspector;
mod material_picker;
mod navigation;
mod resources;
mod scroll;
mod shortcuts;
#[cfg(test)]
mod tests;
mod uv_editor;
use eframe::egui;
use scene_logic::{
    document::{FrameAsset, FrameLabel, FrameState, SceneDocument},
    drawing::Surface,
    edit::AssetRef,
    geometry::Viewport,
};
use serde_json::Value;
use std::collections::BTreeMap;
use tools_desktop::{
    Document,
    scene::{self, AssetImage},
};

type LabelTexture = (FrameLabel, egui::TextureHandle, scene::Pixels);
struct Ready {
    image: AssetImage,
    key: Value,
    texture: egui::TextureHandle,
    alternate: Option<(AssetImage, egui::TextureHandle)>,
}

#[derive(Default)]
pub struct SceneEditor {
    uv_editor: uv_editor::UvEditor,
    workspace_id: Option<egui::Id>,
    layer_focus: Option<egui::Id>,
    rename_open: bool,
    audio: audio::AudioPanel,
    source: String,
    file: String,
    root: std::path::PathBuf,
    assets: BTreeMap<AssetRef, Ready>,
    labels: BTreeMap<AssetRef, Vec<Option<LabelTexture>>>,
    selected: Option<AssetRef>,
    selected_roots: std::collections::BTreeSet<AssetRef>,
    clipboard: Option<clipboard::Clipboard>,
    error: String,
    drag_origins: BTreeMap<AssetRef, [f64; 2]>,
    dragging: bool,
    history_start: Option<String>,
    scroll: scroll::ScrollState,
    camera: camera::Camera,
    handles: handles::Handles,
    marquee_start: Option<egui::Pos2>,
    group_panel: groups::GroupPanel,
    rename: String,
    create_name: String,
    create_path: String,
    create_key: String,
    create_kind: usize,
    create_sprite: String,
    create_picker: material_picker::MaterialPicker,
    replace_picker: material_picker::MaterialPicker,
    replace_target: Option<String>,
    animations: BTreeMap<AssetRef, (Value, crate::animation_view::Animation)>,
    next_animation_texture: u32,
    animation_started: f64,
    preview: bool,
    destination: Option<Document>,
    preview_origin: Option<(std::path::PathBuf, String)>,
    preview_condition: String,
    entering_preview_scene: bool,
    preview_on: std::collections::BTreeSet<String>,
    preview_groups: BTreeMap<String, bool>,
    pointer: scene_logic::input::Input<AssetRef>,
    revision: u64,
    gpu: Option<tools_platform::gpu::Renderer>,
    gpu_texture: Option<egui::TextureHandle>,
}

impl SceneEditor {
    pub fn stop_audio(&mut self) {
        self.uv_editor = Default::default();
        self.create_picker.close();
        self.replace_picker.close();
        self.rename_open = false;
        self.workspace_id = None;
        self.layer_focus = None;
        self.audio.stop();
        self.destination = None;
        self.preview_origin = None;
        self.clipboard = None;
        self.selected_roots.clear();
        self.history_start = None;
        self.dragging = false;
    }
    pub fn history_previous(&mut self, previous: String) -> Option<String> {
        if self.dragging {
            self.history_start.get_or_insert(previous);
            None
        } else {
            Some(self.history_start.take().unwrap_or(previous))
        }
    }
    pub fn modal_open(&self) -> bool {
        self.uv_editor.active()
            || self.rename_open
            || self.create_picker.active()
            || self.replace_picker.active()
    }
    pub fn workspace_focused(&self, ctx: &egui::Context) -> bool {
        [self.workspace_id, self.layer_focus]
            .into_iter()
            .flatten()
            .any(|id| ctx.memory(|memory| memory.has_focus(id)))
    }
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        self.dragging = false;
        let origin = (document.root().to_owned(), document.file.clone());
        if self.preview_origin.as_ref() != Some(&origin) {
            self.uv_editor = Default::default();
            self.create_picker.close();
            self.replace_picker.close();
            self.replace_target = None;
            self.create_path.clear();
            self.create_name.clear();
            self.rename_open = false;
            self.workspace_id = None;
            self.layer_focus = None;
            if self
                .preview_origin
                .as_ref()
                .is_some_and(|previous| previous.0 != origin.0)
            {
                self.clipboard = None;
            }
            self.selected_roots.clear();
            self.history_start = None;
            self.destination = None;
            self.preview_origin = Some(origin);
        }
        if let Some(mut destination) = self.destination.take() {
            ui.label(&destination.file);
            if !ui.button("編集中のシーンに戻る").clicked() {
                self.show_scene(ui, &mut destination, status, true);
                if self.destination.is_none() {
                    self.destination = Some(destination);
                }
                return;
            }
            self.audio.stop();
            self.entering_preview_scene = true;
        }
        self.show_scene(ui, document, status, false);
    }

    fn show_scene(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
        destination: bool,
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
        let Ok(mut value) =
            tools_core::json::parse(document.text.as_bytes(), tools_platform::read::MAX_READ)
        else {
            self.audio.stop();
            return;
        };
        let Ok(scene) = SceneDocument::from_value(value.clone(), None) else {
            self.audio.stop();
            return;
        };
        if let Ok(layout) = scene.layout() {
            self.audio.show(ui, document.root(), &layout);
        } else {
            self.audio.stop();
        }
        if !destination && let Some(next) = self.insert_panel(ui, document, &scene, &value, status)
        {
            match serde_json::to_string_pretty(&next) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            };
            return;
        }
        if !destination && let Some(next) = self.group_panel.show(ui, &scene, &value, status) {
            match serde_json::to_string_pretty(&next) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            };
            return;
        }
        let preview_changed = !destination
            && ui
                .checkbox(&mut self.preview, "Interaction preview")
                .changed();
        if self.preview {
            ui.add(
                egui::TextEdit::singleline(&mut self.preview_condition)
                    .hint_text("試験用の遷移条件")
                    .char_limit(128),
            );
        }
        let refresh = ui.button("Reload resources").clicked();
        let reload = self.source != document.text
            || self.file != document.file
            || self.root != document.root()
            || refresh
            || self.entering_preview_scene;
        if refresh {
            self.assets.clear();
            self.animations.clear();
            self.animation_started = ui.input(|input| input.time);
        }
        if reload {
            self.reload(ui, document, &scene);
        }
        if self.entering_preview_scene {
            self.scroll = Default::default();
            self.animation_started = ui.input(|input| input.time);
        }
        let Ok(prepared) = scene.prepare(scene::LIMITS) else {
            return;
        };
        if reload {
            self.reload_labels(ui, document, &prepared);
        }
        if preview_changed || std::mem::take(&mut self.entering_preview_scene) {
            if self.preview {
                self.audio.automatic_bgm(document.root(), &prepared.layout);
            } else {
                self.audio.stop();
            }
        }
        if reload || preview_changed {
            self.preview_on = prepared.initial_on.clone();
            self.preview_groups.clear();
            self.pointer.cancel();
            self.revision = self.revision.wrapping_add(1);
        }
        let graph = scene.visibility_graph(&prepared.layout).ok();
        let active_on = if self.preview {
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
        let visible = if self.preview {
            visibility
                .as_ref()
                .map(|v| v.nodes.iter().map(|name| (*name).to_owned()).collect())
                .unwrap_or_else(|| prepared.initial_visible.clone())
        } else {
            prepared.initial_visible.clone()
        };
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
        let elapsed = (ui.input(|input| input.time) - self.animation_started).max(0.0);
        for (reference, (_, animation)) in &mut self.animations {
            if visible.contains(reference.as_str()) {
                match animation.pose(
                    document.root(),
                    ui.ctx(),
                    elapsed,
                    &mut self.next_animation_texture,
                ) {
                    Ok((parts, bounds)) => {
                        animation_parts.insert(reference.clone(), parts);
                        animation_bounds.insert(reference.clone(), bounds);
                    }
                    Err(error) => {
                        *status = format!("{}: {error}", reference.as_str());
                    }
                }
            }
        }
        if !self.animations.is_empty() {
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
                        enabled: true,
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
        if !self.preview {
            self.camera.toolbar(ui);
        }
        let size = egui::vec2(ui.available_width().max(1.0), 300.0);
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        self.workspace_id = Some(response.id);
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let dimensions = [f64::from(size.x), f64::from(size.y)];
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
        if self.scroll.update(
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
        ) {
            self.pointer.cancel();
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
        painter.rect_filled(response.rect, 0.0, egui::Color32::BLACK);
        let plans = frame.draw_with_resources(view, surface, &labels, &animation_parts);
        if plans.iter().any(|(_, plan)| {
            plan.quads
                .iter()
                .any(|quad| quad.blend != scene_logic::animation::DEFAULT_BLEND)
        }) {
            let pixels: BTreeMap<_, _> = selected_assets
                .values()
                .flat_map(|(image, _, _)| {
                    image
                        .patches
                        .iter()
                        .map(|patch| (patch.texture, &image.pixels))
                })
                .chain(self.labels.values().flatten().filter_map(|label| {
                    label
                        .as_ref()
                        .map(|(frame, _, pixels)| (frame.texture, pixels))
                }))
                .chain(
                    self.animations
                        .values()
                        .flat_map(|(_, animation)| animation.gpu_pixels()),
                )
                .collect();
            match crate::gpu_canvas::render_gpu(
                &painter,
                response.rect,
                surface,
                &plans,
                &pixels,
                &mut self.gpu,
                &mut self.gpu_texture,
            ) {
                Ok(_) => {}
                Err(error) => *status = error,
            }
        } else {
            for (_, plan) in plans {
                let [x, y, w, h] = plan.scissor;
                let ratio = f64::from(ui.ctx().pixels_per_point());
                let clip = egui::Rect::from_min_size(
                    response.rect.min
                        + egui::vec2(
                            (x / ratio) as f32,
                            ((f64::from(surface.framebuffer[1]) - y - h) / ratio) as f32,
                        ),
                    egui::vec2((w / ratio) as f32, (h / ratio) as f32),
                );
                let painter = painter.with_clip_rect(clip.intersect(response.rect));
                for quad in plan.quads {
                    let Some(texture) = textures.get(&quad.texture) else {
                        continue;
                    };
                    let mut mesh = egui::Mesh::with_texture(*texture);
                    for [x, y, u, v] in quad.vertices {
                        // Invert the renderer's normalized clip projection to egui surface coordinates.
                        let pos = response.rect.min
                            + egui::vec2(
                                ((x + 1.0) * dimensions[0] / 2.0) as f32,
                                ((1.0 - y) * dimensions[1] / 2.0) as f32,
                            );
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv: egui::pos2(u as f32, v as f32),
                            color: egui::Color32::from_rgba_unmultiplied(
                                (quad.tint[0] * 255.0).round() as u8,
                                (quad.tint[1] * 255.0).round() as u8,
                                (quad.tint[2] * 255.0).round() as u8,
                                (quad.tint[3] * 255.0).round() as u8,
                            ),
                        });
                    }
                    mesh.indices.extend(0..6);
                    painter.add(egui::Shape::mesh(mesh));
                }
            }
        }
        if self.preview {
            if let (Some(graph), Some(visibility)) = (graph.as_ref(), visibility.as_ref()) {
                let context = scene_logic::input::Context {
                    scene_instance: 1,
                    layout_revision: self.revision,
                };
                let point = ui.input(|input| input.pointer.interact_pos());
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
                let top = hits
                    .iter()
                    .rev()
                    .find(|hit| hit.enabled)
                    .map(|hit| &hit.target);
                if response.hovered() && ui.input(|input| input.pointer.primary_pressed()) {
                    self.pointer.press(
                        context,
                        0,
                        &hits,
                        None,
                        scene_logic::input::HitSelection::Frontmost,
                    );
                }
                if ui.input(|input| input.pointer.primary_released()) {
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
                                            self.destination =
                                                Some(navigation::load(document.root(), next)?);
                                            self.entering_preview_scene = true;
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
                            _ => {}
                        }
                    }
                } else if self.pointer.active_press().is_some() {
                    self.pointer.move_over(0, context, top);
                }
            }
            return;
        }
        let (handle_active, handle_changed) = self
            .selected
            .as_ref()
            .and_then(|reference| {
                if reference.parts().0 == scene_logic::edit::Kind::Background {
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
        if handle_active {
            self.drag_origins.clear();
        }
        self.dragging = handle_active && ui.input(|input| input.pointer.primary_down());
        if !handle_active
            && (response.clicked()
                || response.drag_started_by(egui::PointerButton::Primary)
                || response.secondary_clicked())
            && let Some(point) = response.interact_pointer_pos()
        {
            let local = point - response.rect.min;
            let hit = frame
                .frontmost_visual_path(view, &[[f64::from(local.x), f64::from(local.y)]])
                .cloned();
            if hit.is_none()
                && response.drag_started_by(egui::PointerButton::Primary)
                && ui.input(|input| input.modifiers.shift)
            {
                self.marquee_start = Some(point - response.drag_delta());
                self.drag_origins.clear();
            } else {
                let preserve = (response.secondary_clicked() || response.drag_started())
                    && hit
                        .as_ref()
                        .is_some_and(|reference| self.selected_roots.contains(reference));
                let extend = response.clicked() && ui.input(|input| input.modifiers.command);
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
                let mut targets = self.selected_roots.clone();
                if let Some(reference) = &self.selected {
                    targets.insert(reference.clone());
                }
                for reference in targets {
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
        ui.horizontal_wrapped(|ui| {
            for reference in prepared.layout.nodes.keys() {
                let root = prepared.layout.nodes[reference].owner.is_none()
                    && prepared.layout.layers.contains(reference);
                let layer = ui.selectable_label(
                    self.selected.as_ref() == Some(reference)
                        || self.selected_roots.contains(reference),
                    reference.as_str(),
                );
                if layer.clicked() {
                    layer.request_focus();
                    self.layer_focus = Some(layer.id);
                    if root && ui.input(|input| input.modifiers.command) {
                        if !self.selected_roots.remove(reference) {
                            self.selected_roots.insert(reference.clone());
                        }
                        self.selected = self.selected_roots.last().cloned();
                    } else {
                        self.selected_roots.clear();
                        if root {
                            self.selected_roots.insert(reference.clone());
                        }
                        self.selected = Some(reference.clone());
                    }
                    self.drag_origins.clear();
                }
            }
        });
        let mut changed = handle_changed;
        let shortcuts = self.workspace_focused(ui.ctx())
            && !self.uv_editor.active()
            && !self.preview
            && !self.rename_open;
        let select_all =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
        let copy =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C));
        let paste =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::V));
        let delete = shortcuts
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });
        if shortcuts
            && let Some(result) = shortcuts::nudge(
                ui,
                &value,
                &prepared.layout,
                &self.selected_roots,
                self.selected.as_ref(),
            )
        {
            match result {
                Ok(next) => {
                    value = next;
                    changed = true;
                }
                Err(error) => *status = error,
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
                    self.selected = None;
                    self.selected_roots = selection;
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        ui.horizontal(|ui| {
            if ui.button("配置要素を全選択").clicked() || select_all {
                self.selected_roots = prepared
                    .layout
                    .layers
                    .iter()
                    .filter(|reference| prepared.layout.nodes[*reference].owner.is_none())
                    .cloned()
                    .collect();
            }
            if (ui
                .add_enabled(!self.selected_roots.is_empty(), egui::Button::new("コピー"))
                .clicked()
                || copy)
                && !self.selected_roots.is_empty()
            {
                match clipboard::Clipboard::capture(&scene, &self.selected_roots) {
                    Ok(clipboard) => self.clipboard = Some(clipboard),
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
                        self.selected = None;
                        self.selected_roots = selection;
                        changed = true;
                    }
                    Err(error) => *status = error,
                }
            }
            if (ui
                .add_enabled(
                    !self.selected_roots.is_empty(),
                    egui::Button::new("選択要素を削除"),
                )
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
                    .delete_assets(&self.selected_roots, &BTreeMap::new())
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
        if let Some(reference) = &self.selected
            && let Some(result) = groups::layer_controls(ui, &scene, &value, reference)
        {
            match result {
                Ok(next) => {
                    value = next;
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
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
            if !changed
                && let Some((next, selected)) =
                    conversion::show(ui, document.root(), &scene, &reference, &value, status)
            {
                match serde_json::to_string_pretty(&next) {
                    Ok(text) => {
                        document.text = text;
                        self.selected_roots = std::collections::BTreeSet::from([selected.clone()]);
                        self.selected = Some(selected);
                    }
                    Err(error) => *status = error.to_string(),
                }
                return;
            }
            response.context_menu(|ui| {
                ui.text_edit_singleline(&mut self.rename);
                for (label, action) in [
                    ("Rename", "rename"),
                    ("Duplicate", "duplicate"),
                    ("Delete", "delete"),
                ] {
                    if ui.button(label).clicked() {
                        let result = match action {
                            "rename" => scene.rename_asset(&reference, &self.rename),
                            "duplicate" => {
                                scene.duplicate_asset(&reference, &self.rename, &BTreeMap::new())
                            }
                            _ => scene.delete_assets(
                                &std::collections::BTreeSet::from([reference.clone()]),
                                &BTreeMap::new(),
                            ),
                        };
                        match result
                            .map_err(|e| format!("{e:?}"))
                            .and_then(|next| scene::edited_value(&value, next))
                        {
                            Ok(next) => {
                                value = next;
                                changed = true;
                                self.selected = None;
                            }
                            Err(error) => *status = error,
                        };
                        ui.close_menu();
                    }
                }
            });
        }
        if !handle_active
            && response.dragged_by(egui::PointerButton::Primary)
            && !self.drag_origins.is_empty()
        {
            self.dragging = true;
            let delta = response.drag_delta();
            // Scene displacement = CSS movement / viewport scale, with the upward Y axis.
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
                        *peer != reference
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
        if let Some(record) = self
            .selected
            .as_ref()
            .and_then(|reference| scene::record(&mut value, reference, &prepared.layout))
        {
            changed |= inspector::inspector(
                ui,
                record,
                self.selected
                    .as_ref()
                    .is_some_and(|reference| reference.parts().0 == scene_logic::edit::Kind::Image),
                status,
            );
            if let Some(kind) = self.selected.as_ref().map(|reference| reference.parts().0) {
                changed |= self.replace_material(ui, document.root(), record, kind, status);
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
            ui.collapsing("Asset properties", |ui| {
                changed |=
                    crate::json_editor::show(ui, record, ui.id().with("asset-property-tree"));
            });
        }
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
        if !self.error.is_empty() {
            ui.collapsing("Resource errors", |ui| {
                ui.label(&self.error);
            });
        }
    }
}
