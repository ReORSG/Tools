use crate::scene_view::{AssetRef, BTreeMap, FrameAsset, Value, Viewport, canvas::camera, egui};
use scene_logic::{
    drawing::ContentBounds,
    scroll::{ScrollPosition, last_scroll_target, wheel_delta},
};

#[derive(Default)]
pub(in crate::scene_view) struct FrameDrag {
    active: Option<(String, egui::Pos2, [f64; 2], [f64; 2])>,
}

pub(in crate::scene_view) struct FrameDragInput<'a, 'data> {
    pub response: &'a egui::Response,
    pub painter: &'a egui::Painter,
    pub view: Viewport,
    pub groups: &'a BTreeMap<&'data str, scene_logic::document::ScrollGroupBinding<'data>>,
    pub enabled: bool,
    pub camera: &'a camera::Camera,
}

impl FrameDrag {
    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &egui::Ui,
        input: FrameDragInput<'_, '_>,
        value: &mut Value,
    ) -> (bool, bool) {
        let FrameDragInput {
            response,
            painter,
            view,
            groups,
            enabled,
            camera,
        } = input;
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
        let center = |group: &scene_logic::document::ScrollGroupBinding<'_>| {
            std::array::from_fn(|axis| {
                group.viewport.rect.origin[axis] + group.viewport.rect.size[axis] / 2.0
            })
        };
        if !enabled || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.active = None;
        }
        if enabled
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(start) = ui.input(|input| input.pointer.press_origin())
            && let Some(registry) = value["scroll_groups"].as_object()
        {
            for name in registry.keys().rev() {
                if let Some(group) = groups.get(name.as_str()) {
                    let rect = frame_rect(center(group), group.viewport.rect.size);
                    let handle =
                        egui::Rect::from_min_size(rect.left_top(), egui::vec2(100.0, 20.0));
                    if handle.contains(start)
                        || (rect.expand(6.0).contains(start) && !rect.shrink(6.0).contains(start))
                    {
                        self.active = Some((name.clone(), start, center(group), center(group)));
                        break;
                    }
                }
            }
        }
        if let Some((_, start, origin, next)) = self.active.as_mut()
            && let Some(point) = ui.input(|input| input.pointer.interact_pos())
        {
            let delta = point - *start;
            *next = [
                camera.scroll_frame_position(origin[0], f64::from(delta.x) / view.scale),
                camera.scroll_frame_position(origin[1], -f64::from(delta.y) / view.scale),
            ];
        }
        for (&name, group) in groups {
            let moving = self
                .active
                .as_ref()
                .filter(|(active, _, _, _)| active == name);
            let rect = frame_rect(
                moving.map_or_else(|| center(group), |(_, _, _, next)| *next),
                group.viewport.rect.size,
            );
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
                painter.rect_filled(
                    egui::Rect::from_min_size(rect.left_top(), egui::vec2(100.0, 20.0)),
                    0.0,
                    color,
                );
                painter.text(
                    rect.left_top() + egui::vec2(3.0, 3.0),
                    egui::Align2::LEFT_TOP,
                    format!("移動: {name}"),
                    egui::FontId::proportional(12.0),
                    egui::Color32::BLACK,
                );
            }
        }
        let active = self.active.is_some();
        let mut changed = false;
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && let Some((name, _, origin, next)) = self.active.take()
            && origin != next
            && let Some(group) = groups.get(name.as_str())
            && scene_logic::scroll::ScrollViewport::new(
                next,
                group.viewport.rect.size,
                group.viewport.axes,
            )
            .is_some()
        {
            value["scroll_groups"][&name]["px"] = serde_json::json!(next[0]);
            value["scroll_groups"][&name]["py"] = serde_json::json!(next[1]);
            changed = true;
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.active = None;
        }
        (active, changed)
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
