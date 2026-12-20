use crate::scene_view::{AssetRef, Value, Viewport, egui, scene};
use scene_logic::{asset::PathUse, drawing::Rect, edit::Kind, geometry::Affine};
use tools_core::editor_transform::TransformDrag;

#[derive(Clone, Copy)]
enum Mode {
    Scale,
    Rotate,
}

#[derive(Default)]
pub(in crate::scene_view) struct Handles {
    drag: Option<(AssetRef, TransformDrag, Mode)>,
}

pub(in crate::scene_view) struct Frame<'a> {
    pub reference: &'a AssetRef,
    pub bounds: Rect,
    pub transform: Affine,
    pub view: Viewport,
    pub response: &'a egui::Response,
    pub painter: &'a egui::Painter,
}

impl Handles {
    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &egui::Ui,
        frame: Frame<'_>,
        record: &mut Value,
        status: &mut String,
    ) -> (bool, bool) {
        let Frame {
            reference,
            bounds,
            transform,
            view,
            response,
            painter,
        } = frame;
        let project = |local: [f64; 2]| {
            let world = transform.project(local);
            response.rect.min
                + egui::vec2(
                    (view.center[0] + world[0] * view.scale) as f32,
                    (view.center[1] - world[1] * view.scale) as f32,
                )
        };
        let corners = bounds.corners().map(project);
        let center = project([0.0; 2]);
        // Rotation handle extends 55 logical pixels from the top midpoint, along its outward unit vector.
        let top = corners[2].lerp(corners[3], 0.5);
        let normal = top - center;
        let rotation = if normal.length() > 0.0 {
            top + normal.normalized() * (55.0 * view.scale) as f32
        } else {
            top
        };
        let stroke = egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE);
        for (a, b) in [(0, 1), (1, 3), (3, 2), (2, 0)] {
            painter.line_segment([corners[a], corners[b]], stroke);
        }
        for corner in corners {
            painter.rect_filled(
                egui::Rect::from_center_size(corner, egui::vec2(7.0, 7.0)),
                0.0,
                egui::Color32::LIGHT_BLUE,
            );
        }
        painter.line_segment([top, rotation], stroke);
        painter.circle_filled(rotation, 4.0, egui::Color32::LIGHT_BLUE);
        let world = |point: egui::Pos2| {
            let local = point - response.rect.min;
            // World position = signed CSS displacement from the viewport center / scale.
            [
                (f64::from(local.x) - view.center[0]) / view.scale,
                (view.center[1] - f64::from(local.y)) / view.scale,
            ]
        };
        let mut changed = false;
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(point) = response.interact_pointer_pos()
        {
            let start = ui
                .input(|input| input.pointer.press_origin())
                .unwrap_or(point);
            let fit = (f64::from(response.rect.width()) / scene_logic::geometry::SCENE_WIDTH)
                .min(f64::from(response.rect.height()) / scene_logic::geometry::SCENE_HEIGHT);
            let radius = (14.0 * fit) as f32;
            let mode = if rotation.distance(start) <= radius {
                Some(Mode::Rotate)
            } else if corners
                .iter()
                .any(|corner| corner.distance(start) <= radius)
            {
                Some(Mode::Scale)
            } else {
                None
            };
            if let Some(mode) = mode
                && let Some(drag) = TransformDrag::new(
                    [
                        record["px"].as_f64().unwrap_or_default(),
                        record["py"].as_f64().unwrap_or_default(),
                    ],
                    [
                        record["sx"].as_f64().unwrap_or(1.0),
                        record["sy"].as_f64().unwrap_or(1.0),
                    ],
                    record["rotate"].as_f64().unwrap_or_default(),
                    world(start),
                )
            {
                self.drag = Some((reference.clone(), drag, mode));
            }
        }
        let active = self
            .drag
            .as_ref()
            .is_some_and(|(selected, _, _)| selected == reference);
        if active
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
            && let Some((_, drag, mode)) = self.drag.as_ref()
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            let shift = ui.input(|input| input.modifiers.shift);
            match mode {
                Mode::Rotate => {
                    if let Some(angle) = drag.rotate(world(point), shift) {
                        record["rotate"] = serde_json::json!(angle);
                        changed = true;
                    }
                }
                Mode::Scale => {
                    if let Some(scale) = drag.scale(world(point), shift) {
                        let mut next = record.clone();
                        next["sx"] = serde_json::json!(scale[0]);
                        next["sy"] = serde_json::json!(scale[1]);
                        if reference.parts().0 == Kind::Window
                            && let Err(error) = scene_logic::document::WindowBinding::parse(
                                &next,
                                PathUse::Runtime,
                                scene::LIMITS,
                            )
                        {
                            *status = format!("{error:?}");
                        } else {
                            *record = next;
                            changed = true;
                        }
                    }
                }
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
        (active, changed)
    }
}
