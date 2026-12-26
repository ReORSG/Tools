mod geometry;
mod window;

use crate::scene_view::{AssetRef, Value, Viewport, egui};
use geometry::{Geometry, Handle};
use scene_logic::{drawing::Rect, edit::Kind, geometry::Affine};
use std::path::Path;
use tools_core::{editor_resize::ResizeAxes, editor_transform::TransformDrag};
use window::WindowResize;

struct Drag {
    reference: AssetRef,
    transform: TransformDrag,
    handle: Handle,
    cursor: egui::CursorIcon,
    window: Option<WindowResize>,
}

#[derive(Default)]
pub(in crate::scene_view) struct Handles {
    drag: Option<Drag>,
}

pub(in crate::scene_view) struct Frame<'a> {
    pub reference: &'a AssetRef,
    pub bounds: Rect,
    pub transform: Affine,
    pub view: Viewport,
    pub response: &'a egui::Response,
    pub painter: &'a egui::Painter,
    pub root: &'a Path,
    pub resources_ready: bool,
}

impl Frame<'_> {
    fn geometry(&self) -> Geometry {
        let project = |local: [f64; 2]| {
            let world = self.transform.project(local);
            self.response.rect.min
                + egui::vec2(
                    (self.view.center[0] + world[0] * self.view.scale) as f32,
                    (self.view.center[1] - world[1] * self.view.scale) as f32,
                )
        };
        Geometry::new(
            self.bounds.corners().map(project),
            project([0.0; 2]),
            self.view.scale,
        )
    }

    fn world(&self, point: egui::Pos2) -> [f64; 2] {
        let local = point - self.response.rect.min;
        // World position = signed CSS displacement from the viewport center / scale.
        [
            (f64::from(local.x) - self.view.center[0]) / self.view.scale,
            (self.view.center[1] - f64::from(local.y)) / self.view.scale,
        ]
    }
}

impl Drag {
    fn start(
        frame: &Frame<'_>,
        record: &Value,
        start: egui::Pos2,
        handle: Handle,
        cursor: egui::CursorIcon,
    ) -> Result<Self, String> {
        let transform = TransformDrag::new(
            [
                record["px"].as_f64().unwrap_or_default(),
                record["py"].as_f64().unwrap_or_default(),
            ],
            [
                record["sx"].as_f64().unwrap_or(1.0),
                record["sy"].as_f64().unwrap_or(1.0),
            ],
            record["rotate"].as_f64().unwrap_or_default(),
            frame.world(start),
        )
        .ok_or("Invalid transform")?;
        let window = if handle.axes().is_some() && frame.reference.parts().0 == Kind::Window {
            Some(WindowResize::new(
                frame.root,
                record,
                frame.resources_ready,
            )?)
        } else {
            None
        };
        Ok(Self {
            reference: frame.reference.clone(),
            transform,
            handle,
            cursor,
            window,
        })
    }

    fn update(&self, record: &mut Value, pointer: [f64; 2], shift: bool) -> Result<bool, String> {
        if let Some(axes) = self.handle.axes() {
            if let Some(window) = &self.window {
                if let Some(next) = window.resize(record, self.transform, pointer, axes, shift)? {
                    *record = next;
                    return Ok(true);
                }
            } else if let Some(scale) = self
                .transform
                .scale(pointer, shift && axes == ResizeAxes::Both)
            {
                let mut changed = false;
                for (axis, (key, scale)) in
                    [("sx", scale[0]), ("sy", scale[1])].into_iter().enumerate()
                {
                    if axes.includes(axis) && record[key].as_f64() != Some(scale) {
                        record[key] = serde_json::json!(scale);
                        changed = true;
                    }
                }
                return Ok(changed);
            }
        } else if let Some(angle) = self.transform.rotate(pointer, shift)
            && record["rotate"].as_f64() != Some(angle)
        {
            record["rotate"] = serde_json::json!(angle);
            return Ok(true);
        }
        Ok(false)
    }
}

impl Handles {
    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &egui::Ui,
        frame: Frame<'_>,
        record: &mut Value,
        status: &mut String,
    ) -> (bool, bool) {
        let geometry = frame.geometry();
        geometry.draw(frame.painter);
        let response = frame.response;
        let mut captured = false;
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(point) = response.interact_pointer_pos()
        {
            let start = ui
                .input(|input| input.pointer.press_origin())
                .unwrap_or(point);
            if let Some(handle) = geometry.hit(start) {
                captured = true;
                match Drag::start(&frame, record, start, handle, geometry.cursor(handle)) {
                    Ok(drag) => self.drag = Some(drag),
                    Err(error) => *status = error,
                }
            }
        }
        let active = self
            .drag
            .as_ref()
            .filter(|drag| &drag.reference == frame.reference);
        let mut changed = false;
        if let Some(drag) = active {
            captured = true;
            ui.ctx().set_cursor_icon(drag.cursor);
            if (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
                && let Some(point) = response
                    .interact_pointer_pos()
                    .or_else(|| ui.input(|input| input.pointer.interact_pos()))
            {
                match drag.update(
                    record,
                    frame.world(point),
                    ui.input(|input| input.modifiers.shift),
                ) {
                    Ok(updated) => {
                        changed = updated;
                        if updated {
                            status.clear();
                        }
                    }
                    Err(error) => *status = error,
                }
            }
        } else if response.hovered()
            && let Some(point) = ui.input(|input| input.pointer.hover_pos())
        {
            if let Some(handle) = geometry.hit(point) {
                ui.ctx().set_cursor_icon(geometry.cursor(handle));
            } else if frame
                .transform
                .unproject(frame.world(point))
                .is_some_and(|local| frame.bounds.contains(local))
            {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
        (captured, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn edge_drags_change_only_the_selected_axis() {
        let context = egui::Context::default();
        let reference = AssetRef::parse("ui.image.test").unwrap();
        let mut handles = Handles::default();
        let mut record = json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0});
        let mut status = String::new();
        let center = std::cell::Cell::new(egui::Pos2::ZERO);
        let mut run = |events| {
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.allocate_response(
                            egui::vec2(400.0, 300.0),
                            egui::Sense::click_and_drag(),
                        );
                        center.set(response.rect.center());
                        let transform = Affine::placement(
                            [0.0; 2],
                            [
                                record["sx"].as_f64().unwrap(),
                                record["sy"].as_f64().unwrap(),
                            ],
                            0.0,
                            [false; 2],
                        );
                        handles.show(
                            ui,
                            Frame {
                                reference: &reference,
                                bounds: Rect {
                                    origin: [-50.0, -30.0],
                                    size: [100.0, 60.0],
                                },
                                transform,
                                view: Viewport {
                                    scale: 1.0,
                                    center: [200.0, 150.0],
                                    origin: [0.0; 2],
                                    size: [400.0, 300.0],
                                },
                                response: &response,
                                painter: ui.painter(),
                                root: Path::new("."),
                                resources_ready: false,
                            },
                            &mut record,
                            &mut status,
                        );
                    });
                },
            );
            (
                output,
                [
                    record["sx"].as_f64().unwrap(),
                    record["sy"].as_f64().unwrap(),
                ],
            )
        };
        run(vec![]);
        let center = center.get();
        let right = center + egui::vec2(50.0, 0.0);
        let top = center + egui::vec2(0.0, -30.0);
        for (start, end, cursor, expected) in [
            (
                right,
                right + egui::vec2(50.0, 10.0),
                egui::CursorIcon::ResizeHorizontal,
                [2.0, 1.0],
            ),
            (
                top,
                top + egui::vec2(10.0, -30.0),
                egui::CursorIcon::ResizeVertical,
                [2.0, 2.0],
            ),
        ] {
            let (hover, _) = run(vec![egui::Event::PointerMoved(start)]);
            assert_eq!(hover.platform_output.cursor_icon, cursor);
            run(vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }]);
            run(vec![egui::Event::PointerMoved(end)]);
            let (_, scale) = run(vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert_eq!(scale, expected);
        }
        assert_eq!(record["sx"], 2.0);
        assert_eq!(record["sy"], 2.0);
        assert!(status.is_empty(), "{status}");
    }
}
