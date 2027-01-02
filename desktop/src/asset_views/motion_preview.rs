use eframe::egui;
use scene_logic::{
    document::{FrameAsset, FrameState, SceneDocument},
    drawing::{DrawPlan, Rect, Surface},
    edit::AssetRef,
    geometry::Viewport,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};
use tools_desktop::Document;

#[derive(Default)]
pub struct MotionPreview {
    root: PathBuf,
    source: Value,
    animation: Option<crate::asset_views::animation_view::Animation>,
    load_error: Option<String>,
    texture_id: u32,
    renderer: Option<tools_platform::gpu::Renderer>,
    texture: Option<egui::TextureHandle>,
    time: f64,
    playing: bool,
    speed: usize,
    repeat: bool,
    zoom: usize,
    bounds: Option<Rect>,
    pixels: Option<tools_desktop::scene::Pixels>,
    displayed: Option<(Surface, Vec<(AssetRef, DrawPlan)>)>,
}
const SPEEDS: [f64; 5] = [1.0, 0.25, 0.5, 1.5, 2.0];
const ZOOMS: [f64; 4] = [1.0, 1.5, 2.0, 4.0];

impl MotionPreview {
    pub(crate) fn show_viewer(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        source: Value,
    ) -> Result<(), String> {
        self.show_asset_at(ui, root, source, None, true)
    }

    fn controls(&mut self, ui: &mut egui::Ui, viewer: bool) {
        let mut step = 0.0;
        let was_playing = self.playing;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.playing, "再生")
                .on_hover_text("スペースまたはプレビューをクリック");
            if viewer {
                if ui.button("先頭").clicked() {
                    self.time = 0.0;
                    self.playing = false;
                }
                if ui.button("−1コマ").on_hover_text("← 1/60秒戻る").clicked() {
                    step = -1.0;
                }
                if ui.button("＋1コマ").on_hover_text("→ 1/60秒進む").clicked() {
                    step = 1.0;
                }
            }
            let field = crate::widgets::numeric_input::drag(ui, &mut self.time, |field| {
                field.range(0.0..=f64::MAX).speed(1.0 / 60.0).suffix(" 秒")
            });
            if field.changed() || field.response.has_focus() {
                self.playing = false;
            }
        });
        if !ui.ctx().wants_keyboard_input() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
                self.playing = !self.playing;
            }
            step = if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                -1.0
            } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight))
            {
                1.0
            } else {
                step
            };
        }
        if step != 0.0 {
            self.playing = false;
            // One preview frame is 1/60 second, matching the existing time control.
            self.time = (self.time + step / 60.0).max(0.0);
        }
        if self.playing {
            if !was_playing
                && self
                    .animation
                    .as_ref()
                    .is_some_and(|animation| animation.finished())
            {
                self.time = 0.0;
            }
            // Playback time increment = frame interval × selected playback rate.
            self.time += f64::from(ui.input(|input| input.stable_dt))
                * if viewer { SPEEDS[self.speed] } else { 1.0 };
        }

        if viewer {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.repeat, "終了後に繰り返す");
                ui.label("速度");
                for index in [1, 2, 0, 3, 4] {
                    ui.selectable_value(&mut self.speed, index, format!("{}倍", SPEEDS[index]));
                }
                ui.separator();
                ui.label("表示");
                for (index, zoom) in ZOOMS.iter().enumerate() {
                    ui.selectable_value(&mut self.zoom, index, format!("{zoom}倍"));
                }
            });
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        project: &Value,
        position: (usize, usize, f64),
        status: &mut String,
    ) {
        let result = (|| -> Result<(), String> {
            let (sequence, stage, seconds) = position;
            let sequence = &project["sequences"][sequence];
            let actor = project["actors"]
                .as_array()
                .and_then(|rows| {
                    rows.iter()
                        .find(|actor| actor["id"] == sequence["actor_id"])
                })
                .ok_or("Motion actor missing")?;
            let asset =
                &project["assets"][actor["source_ref"].as_str().ok_or("Missing actor source")?];
            let file = asset["local_path"]
                .as_str()
                .ok_or("Missing animation path")?;
            let file = format!(
                "./{}",
                tools_desktop::other_documents::motion_relative(doc.root(), file)?
            );
            let key = sequence["stages"][stage]
                .as_str()
                .ok_or("Missing stage motion")?;
            let source = json!({"file":file,"key":key,"armature_name":actor["armature_name"]});
            self.show_asset_at(ui, doc.root(), source, Some(seconds), false)
        })();
        if let Err(error) = result {
            *status = error;
            self.playing = false;
        }
    }

    pub fn show_asset(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        source: Value,
    ) -> Result<(), String> {
        self.show_asset_at(ui, root, source, None, false)
    }

    pub(crate) fn show_first_frame(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        source: Value,
    ) -> Result<(), String> {
        self.show_asset_at(ui, root, source, Some(0.0), false)
    }

    fn show_asset_at(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        source: Value,
        seconds: Option<f64>,
        viewer: bool,
    ) -> Result<(), String> {
        if self.root != root || self.source != source {
            self.animation = None;
            self.load_error = None;
            self.root = root.into();
            self.source = source.clone();
            self.time = 0.0;
            self.bounds = None;
            self.playing = seconds.is_none();
            self.texture_id = 0;
            self.pixels = None;
            self.displayed = None;
        }
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        if self.animation.is_none() {
            match crate::asset_views::animation_view::Animation::load_authoring(root, &source) {
                Ok(animation) => self.animation = Some(animation),
                Err(error) => {
                    self.playing = false;
                    self.load_error = Some(error.clone());
                    return Err(error);
                }
            }
        }
        if let Some(seconds) = seconds {
            self.time = seconds;
            self.playing = false;
        } else {
            self.controls(ui, viewer);
        }
        let animation = self.animation.as_mut().ok_or("Animation not loaded")?;
        animation.show_dynamic_controls(ui, root, &mut self.texture_id);
        let (parts, bounds) = animation
            .pose(root, ui.ctx(), self.time, &mut self.texture_id)
            .inspect_err(|_| self.playing = false)?;
        if seconds.is_none() && self.playing && animation.finished() {
            if viewer && self.repeat {
                self.time = 0.0;
            } else {
                self.playing = false;
            }
            ui.ctx().request_repaint();
        }
        for warning in animation.warnings() {
            ui.colored_label(egui::Color32::YELLOW, warning);
        }
        let reference = AssetRef::parse("animation.preview").ok_or("Invalid preview reference")?;
        // A transient Scene owner lets the same SceneLogic frame projection render the motion.
        let transient = SceneDocument::from_resolved_value(
            json!({"version":scene_logic::migration::CURRENT_SCENE_VERSION,"scene":"preview","assets":{"bgm":{},"se":{},"background":{},"animation":{"preview":{"file":source["file"],"key":source["key"],"px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":["animation.preview"],"critical":[],"prefetch":[]}),
            None,
        )?;
        let prepared = transient
            .prepare(scene_logic::window::OutputLimits::UNBOUNDED)
            .map_err(|e| format!("{e:?}"))?;
        let assets = BTreeMap::from([(
            reference.clone(),
            FrameAsset {
                local_bounds: bounds,
                patches: &[],
                enabled: true,
            },
        )]);
        let frame = prepared.frame(
            &assets,
            &FrameState {
                visible: &prepared.initial_visible,
                scroll_positions: &BTreeMap::new(),
                pressed: None,
            },
        );
        let height = if viewer {
            (ui.available_height() - 40.0).max(60.0)
        } else {
            260.0
        };
        let size = egui::vec2(ui.available_width().max(1.0), height);
        let (response, painter) = ui.allocate_painter(
            size,
            if seconds.is_none() {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        if seconds.is_none() && response.clicked() {
            self.playing = !self.playing;
            if self.playing && animation.finished() {
                self.time = 0.0;
            }
            ui.ctx().request_repaint();
        }
        if self.playing {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let dimensions = [f64::from(size.x), f64::from(size.y)];
        let view = if parts.is_empty() {
            Viewport::show_all(dimensions, [0.0; 4]).ok_or("Invalid motion viewport")?
        } else {
            let bounds = self.bounds.map_or(bounds, |previous| {
                let origin =
                    std::array::from_fn(|axis| previous.origin[axis].min(bounds.origin[axis]));
                // Accumulate the union of sampled content so framing does not shrink while playing.
                let size = std::array::from_fn(|axis| {
                    (previous.origin[axis] + previous.size[axis])
                        .max(bounds.origin[axis] + bounds.size[axis])
                        - origin[axis]
                });
                Rect { origin, size }
            });
            self.bounds = Some(bounds);
            // Fit the content extent with padding and place its midpoint at the canvas center.
            let scale = ((dimensions[0] / (bounds.size[0] + 32.0))
                .min(dimensions[1] / (bounds.size[1] + 32.0)))
            .min(1.0)
                * if viewer { ZOOMS[self.zoom] } else { 1.0 };
            let midpoint = std::array::from_fn::<_, 2, _>(|axis| {
                bounds.origin[axis] + bounds.size[axis] / 2.0
            });
            Viewport {
                scale,
                center: [
                    dimensions[0] / 2.0 - midpoint[0] * scale,
                    dimensions[1] / 2.0 + midpoint[1] * scale,
                ],
                origin: [0.0; 2],
                size: dimensions,
            }
        };
        let surface = Surface::from_css(dimensions, f64::from(ui.ctx().pixels_per_point()))
            .ok_or("Invalid motion surface")?;
        let plans = frame.draw_with_resources(
            view,
            surface,
            &BTreeMap::new(),
            &BTreeMap::from([(reference, parts)]),
        );
        let custom_blend = plans.iter().any(|(_, plan)| {
            plan.quads
                .iter()
                .any(|quad| quad.blend != scene_logic::animation::DEFAULT_BLEND)
        });
        self.pixels = if custom_blend {
            if self
                .displayed
                .as_ref()
                .is_some_and(|(previous_surface, previous_plans)| {
                    *previous_surface == surface
                        && previous_plans
                            .iter()
                            .map(|(reference, plan)| (reference, plan))
                            .eq(plans.iter().map(|(reference, plan)| (*reference, plan)))
                })
                && let (Some(texture), Some(pixels)) = (&self.texture, &self.pixels)
            {
                painter.image(
                    texture.id(),
                    response.rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                Some(pixels.clone())
            } else {
                let pixels = animation.gpu_pixels().collect();
                Some(crate::asset_views::gpu_canvas::render_gpu(
                    &painter,
                    response.rect,
                    surface,
                    &plans,
                    &pixels,
                    &mut self.renderer,
                    &mut self.texture,
                )?)
            }
        } else {
            crate::asset_views::gpu_canvas::draw_meshes(
                &painter,
                response.rect,
                surface,
                plans.iter().map(|(_, plan)| plan),
                &animation.textures().collect(),
            )?;
            None
        };
        self.displayed = Some((
            surface,
            plans
                .into_iter()
                .map(|(reference, plan)| (reference.clone(), plan))
                .collect(),
        ));
        Ok(())
    }

    pub fn capture(&mut self) -> Result<tools_desktop::scene::Pixels, String> {
        self.playing = false;
        if let Some(pixels) = &self.pixels {
            return Ok(pixels.clone());
        }
        let (surface, plans) = self.displayed.as_ref().ok_or("No displayed frame")?;
        let animation = self.animation.as_ref().ok_or("Animation not loaded")?;
        let plans = plans
            .iter()
            .map(|(reference, plan)| (reference, plan.clone()))
            .collect::<Vec<_>>();
        crate::asset_views::gpu_canvas::render_pixels(
            *surface,
            &plans,
            &animation.gpu_pixels().collect(),
            &mut self.renderer,
        )
    }
}
