use crate::scene_view::{AssetRef, BTreeMap, FrameAsset, Value, Viewport, canvas::camera, egui};
use scene_logic::{
    drawing::ContentBounds,
    scroll::{ScrollPosition, last_scroll_target, wheel_delta},
};

use super::gestures::Canvas;
use scene_logic::scroll::{MAX_CENTER_COORDINATE, ScrollViewport};

#[derive(Default)]
pub(in crate::scene_view) struct FrameDrag {
    active: Option<MovingFrame>,
}

struct MovingFrame {
    name: String,
    start: egui::Pos2,
    origin: [f64; 2],
    next: [f64; 2],
    guides: [f64; 2],
}

fn center(viewport: ScrollViewport) -> [f64; 2] {
    // Center = lower bound + half the viewport size.
    std::array::from_fn(|axis| viewport.rect.origin[axis] + viewport.rect.size[axis] / 2.0)
}

fn extent([width, height]: [f64; 2]) -> tools_core::editor_snap::Extent {
    ([0.0, 0.0, width, height], [1.0; 2])
}

fn bounds(canvas: &Canvas<'_>, viewport: ScrollViewport) -> egui::Rect {
    let Canvas { response, view, .. } = *canvas;
    let project = |point: [f64; 2]| {
        response.rect.min
            + egui::vec2(
                (view.center[0] + point[0] * view.scale) as f32,
                (view.center[1] - point[1] * view.scale) as f32,
            )
    };
    let frame_rect = |center: [f64; 2], size: [f64; 2]| {
        egui::Rect::from_center_size(
            project(center),
            egui::vec2((size[0] * view.scale) as f32, (size[1] * view.scale) as f32),
        )
    };
    frame_rect(center(viewport), viewport.rect.size)
}

fn handle(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(rect.left_top(), egui::vec2(100.0, 20.0))
}

impl FrameDrag {
    pub(in crate::scene_view) fn update(
        &mut self,
        ui: &egui::Ui,
        canvas: &Canvas<'_>,
        camera: &camera::Camera,
        positions: &BTreeMap<String, ScrollPosition>,
        value: &Value,
    ) -> Option<(&str, ScrollViewport)> {
        let Canvas {
            response,
            prepared,
            view,
            ..
        } = *canvas;
        let primary = egui::PointerButton::Primary;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.active = None;
            ui.ctx().request_repaint();
            return None;
        }
        let groups = &prepared.scroll_groups;
        let hit = |point: egui::Pos2| {
            value["scroll_groups"]
                .as_object()?
                .keys()
                .rev()
                .find_map(|name| {
                    let viewport = groups.get(name.as_str())?.viewport;
                    let rect = bounds(canvas, viewport);
                    (handle(rect).contains(point)
                        || (rect.expand(6.0).contains(point) && !rect.shrink(6.0).contains(point)))
                    .then_some((name, center(viewport)))
                })
        };
        if response.drag_started_by(primary)
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
            && let Some((name, origin)) = hit(start)
        {
            self.active = Some(MovingFrame {
                name: name.clone(),
                start,
                origin,
                next: origin,
                guides: [f64::NAN; 2],
            });
        }
        if !response.dragged_by(primary) && !response.drag_stopped_by(primary) {
            self.active = None;
        }
        if self.active.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hover_pos().and_then(hit).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let drag = self.active.as_mut()?;
        let viewport = groups.get(drag.name.as_str())?.viewport;
        if let Some(point) = ui.input(|i| i.pointer.interact_pos()) {
            // Scene center = original center + screen displacement / scale, with Y inverted.
            let delta = point - drag.start;
            let position = [
                drag.origin[0] + f64::from(delta.x) / view.scale,
                drag.origin[1] - f64::from(delta.y) / view.scale,
            ];
            let [x, y, gx, gy] = if ui.input(|i| i.modifiers.alt) {
                [position[0], position[1], f64::NAN, f64::NAN]
            } else {
                let mut offsets = BTreeMap::new();
                for (&name, group) in groups {
                    if let Some(position) = positions.get(name) {
                        offsets.extend(
                            group
                                .members
                                .iter()
                                .map(|&member| (member, position.offset())),
                        );
                    }
                }
                let mut peers = canvas.snap_peers(|_| false, &offsets);
                peers.extend(
                    groups
                        .iter()
                        .filter(|(name, _)| **name != drag.name)
                        .map(|(_, g)| (center(g.viewport), extent(g.viewport.rect.size))),
                );
                camera.snap_position(position, extent(viewport.rect.size), &peers)
            };
            drag.guides = [gx, gy];
            drag.next = std::array::from_fn(|axis| {
                if delta[axis] == 0.0 {
                    drag.guides[axis] = f64::NAN;
                    drag.origin[axis]
                } else {
                    [x, y][axis].clamp(-MAX_CENTER_COORDINATE, MAX_CENTER_COORDINATE)
                }
            });
        }
        Some((
            &drag.name,
            ScrollViewport::new(drag.next, viewport.rect.size, viewport.axes)?,
        ))
    }

    pub(in crate::scene_view) fn show(
        &mut self,
        canvas: &Canvas<'_>,
        enabled: bool,
        value: &mut std::borrow::Cow<'_, Value>,
    ) -> (bool, bool) {
        let Canvas {
            response,
            painter,
            prepared,
            ..
        } = *canvas;
        if let Some(drag) = &self.active {
            canvas.draw_guides(drag.guides);
        }
        for (&name, group) in &prepared.scroll_groups {
            let moving = self.active.as_ref().filter(|drag| drag.name == name);
            let rect = bounds(canvas, group.viewport);
            let color = if moving.is_some() {
                egui::Color32::GOLD
            } else {
                egui::Color32::from_rgb(62, 208, 223)
            };
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
            if enabled {
                painter.rect_filled(handle(rect), 0.0, color);
                painter.text(
                    rect.left_top() + egui::vec2(3.0, 3.0),
                    egui::Align2::LEFT_TOP,
                    format!("移動: {name}"),
                    egui::FontId::proportional(12.0),
                    egui::Color32::BLACK,
                );
            }
            if let Some(drag) = moving {
                painter.text(
                    rect.left_top() - egui::vec2(0.0, 3.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("X {:.1}   Y {:.1}", drag.next[0], drag.next[1]),
                    egui::FontId::proportional(13.0),
                    color,
                );
            }
        }
        let active = self.active.is_some();
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && let Some(drag) = self.active.take()
            && drag.origin != drag.next
            && prepared.scroll_groups.contains_key(drag.name.as_str())
        {
            let group = &mut value.to_mut()["scroll_groups"][&drag.name];
            group["px"] = serde_json::json!(drag.next[0]);
            group["py"] = serde_json::json!(drag.next[1]);
            response.ctx.request_repaint();
            return (true, true);
        }
        (active, false)
    }
}

#[derive(Default)]
pub(in crate::scene_view) struct ScrollState {
    pub positions: BTreeMap<String, ScrollPosition>,
    drag: Option<(String, egui::Pos2)>,
}

pub(in crate::scene_view) struct ScrollFrame<'a, 'data> {
    pub value: &'a Value,
    pub prepared: &'a scene_logic::document::PreparedDocument<'data>,
    pub assets: &'a BTreeMap<AssetRef, FrameAsset<'a>>,
    pub visible: BTreeMap<&'a str, bool>,
    pub preview: bool,
}

impl ScrollState {
    pub(in crate::scene_view) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(in crate::scene_view) fn cancel_drag(&mut self) {
        self.drag = None;
    }

    pub fn update(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: Viewport,
        frame: ScrollFrame<'_, '_>,
    ) -> bool {
        let Some(groups) = frame.value["scroll_groups"].as_object() else {
            return false;
        };
        let target_at = |point: egui::Pos2| {
            let local = point - response.rect.min;
            last_scroll_target(
                view,
                [f64::from(local.x), f64::from(local.y)],
                groups.keys().filter_map(|name| {
                    if frame.visible.get(name.as_str()) == Some(&true) {
                        frame
                            .prepared
                            .scroll_groups
                            .get(name.as_str())
                            .map(|group| (name.clone(), group.viewport))
                    } else {
                        None
                    }
                }),
            )
        };
        let target = response.hover_pos().and_then(target_at);
        if !frame.preview {
            self.drag = None;
        }
        if frame.preview && response.drag_started_by(egui::PointerButton::Primary) {
            self.drag = ui
                .input(|input| input.pointer.press_origin())
                .and_then(|start| target_at(start).map(|name| (name, start)));
        }
        let Some(name) = self
            .drag
            .as_ref()
            .map(|(name, _)| name.clone())
            .or_else(|| target.clone())
        else {
            return false;
        };
        let Some(group) = frame.prepared.scroll_groups.get(name.as_str()) else {
            return false;
        };
        if frame.visible.get(name.as_str()) != Some(&true) {
            self.drag = None;
            return false;
        }
        let mut bounds = ContentBounds::default();
        for member in &group.members {
            if let Some(reference) = AssetRef::parse(member)
                && let (Some(asset), Some(matrix)) = (
                    frame.assets.get(&reference),
                    frame.prepared.matrices.get(&reference),
                )
                && bounds
                    .include_transformed(asset.local_bounds, *matrix)
                    .is_err()
            {
                return false;
            }
        }
        let Ok(content) = bounds.rect() else {
            return false;
        };
        let mut position = self
            .positions
            .get(&name)
            .copied()
            .unwrap_or_else(|| group.viewport.position([0.0; 2]).unwrap());
        let record = &groups[&name];
        let axes = [record["scroll_x"] == true, record["scroll_y"] == true];
        if target.as_ref() == Some(&name) {
            ui.input(|input| {
                for event in &input.events {
                    if let egui::Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                    } = event
                    {
                        let mode = match unit {
                            egui::MouseWheelUnit::Point => 0,
                            egui::MouseWheelUnit::Line => 1,
                            egui::MouseWheelUnit::Page => 2,
                        };
                        if let Some(delta) = wheel_delta(
                            axes,
                            [-f64::from(delta.x), -f64::from(delta.y)],
                            mode,
                            modifiers.shift,
                        ) && let Some(next) =
                            group.viewport.move_offset(position, delta, content)
                        {
                            position = next;
                        }
                    }
                }
            });
        }
        let dragging = self.drag.is_some()
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary));
        if dragging
            && let Some((_, last)) = self.drag.as_mut()
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            let delta = point - *last;
            *last = point;
            // Content moves with the pointer; offset is the inverse surface displacement in logical pixels.
            if let Some(next) = group.viewport.move_offset(
                position,
                [
                    -f64::from(delta.x) / view.scale,
                    -f64::from(delta.y) / view.scale,
                ],
                content,
            ) {
                position = next;
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
        self.positions.insert(name, position);
        dragging
    }
}
