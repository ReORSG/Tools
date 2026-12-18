mod audio;
mod creation;

mod groups;
mod inspector;
mod resources;
mod scroll;
#[cfg(test)]
mod tests;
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
    audio: audio::AudioPanel,
    source: String,
    file: String,
    root: std::path::PathBuf,
    assets: BTreeMap<AssetRef, Ready>,
    labels: BTreeMap<AssetRef, Vec<Option<LabelTexture>>>,
    selected: Option<AssetRef>,
    error: String,
    drag_origin: Option<[f64; 2]>,
    scroll: scroll::ScrollState,
    group_panel: groups::GroupPanel,
    rename: String,
    create_name: String,
    create_path: String,
    create_key: String,
    create_kind: usize,
    create_sprite: String,
    animations: BTreeMap<AssetRef, (Value, crate::animation_view::Animation)>,
    next_animation_texture: u32,
    animation_started: f64,
    preview: bool,
    preview_on: std::collections::BTreeSet<String>,
    preview_groups: BTreeMap<String, bool>,
    pointer: scene_logic::input::Input<AssetRef>,
    revision: u64,
    gpu: Option<tools_platform::gpu::Renderer>,
    gpu_texture: Option<egui::TextureHandle>,
}

impl SceneEditor {
    pub fn stop_audio(&mut self) {
        self.audio.stop();
    }
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        if self.root != document.root() || self.file != document.file {
            self.audio.stop();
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
        if let Some(next) = self.insert_panel(ui, document, &scene, &value, status) {
            match serde_json::to_string_pretty(&next) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            };
            return;
        }
        if let Some(next) = self.group_panel.show(ui, &scene, &value, status) {
            match serde_json::to_string_pretty(&next) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            };
            return;
        }
        let preview_changed = ui
            .checkbox(&mut self.preview, "Interaction preview")
            .changed();
        let refresh = ui.button("Reload resources").clicked();
        let reload = self.source != document.text
            || self.file != document.file
            || self.root != document.root()
            || refresh;
        if refresh {
            self.assets.clear();
            self.animations.clear();
            self.animation_started = ui.input(|input| input.time);
        }
        if reload {
            self.reload(ui, document, &scene);
        }
        let Ok(prepared) = scene.prepare(scene::LIMITS) else {
            return;
        };
        if reload {
            self.reload_labels(ui, document, &prepared);
        }
        if preview_changed {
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
        let size = egui::vec2(ui.available_width().max(1.0), 300.0);
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let dimensions = [f64::from(size.x), f64::from(size.y)];
        let Some(view) = Viewport::show_all(dimensions, [0.0; 4]) else {
            return;
        };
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
                                                |_| None,
                                            )
                                            .map_err(|e| format!("{e:?}"))?
                                        {
                                            *status =
                                                format!("Scene transition: {}", next.as_str());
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
        if (response.clicked() || response.drag_started() || response.secondary_clicked())
            && let Some(point) = response.interact_pointer_pos()
        {
            let local = point - response.rect.min;
            self.selected = frame
                .frontmost_visual_path(view, &[[f64::from(local.x), f64::from(local.y)]])
                .cloned();
            self.drag_origin = self
                .selected
                .as_ref()
                .and_then(|reference| scene::record(&mut value, reference, &prepared.layout))
                .and_then(|record| Some([record["px"].as_f64()?, record["py"].as_f64()?]));
        }
        ui.horizontal_wrapped(|ui| {
            for reference in prepared.layout.nodes.keys() {
                if ui
                    .selectable_label(
                        self.selected.as_ref() == Some(reference),
                        reference.as_str(),
                    )
                    .clicked()
                {
                    self.selected = Some(reference.clone());
                    self.drag_origin = None;
                }
            }
        });
        let mut changed = false;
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
        if let Some(record) = self
            .selected
            .as_ref()
            .and_then(|reference| scene::record(&mut value, reference, &prepared.layout))
        {
            if response.dragged()
                && let Some(origin) = self.drag_origin
            {
                let delta = response.drag_delta();
                // Scene Y is upward; convert pointer displacement by the shared viewport scale.
                match scene::move_asset(
                    record,
                    [
                        origin[0] + f64::from(delta.x) / view.scale,
                        origin[1] - f64::from(delta.y) / view.scale,
                    ],
                ) {
                    Ok(()) => changed = true,
                    Err(error) => *status = error,
                }
            }
            changed |= inspector::inspector(
                ui,
                record,
                self.selected
                    .as_ref()
                    .is_some_and(|reference| reference.parts().0 == scene_logic::edit::Kind::Image),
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
