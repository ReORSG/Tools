use super::*;
use scene_logic::{
    drawing::ContentBounds,
    scroll::{ScrollPosition, last_scroll_target, wheel_delta},
};

#[derive(Default)]
pub(super) struct ScrollState {
    pub positions: BTreeMap<String, ScrollPosition>,
    drag: Option<(String, egui::Pos2)>,
}

pub(super) struct ScrollFrame<'a, 'data> {
    pub value: &'a Value,
    pub prepared: &'a scene_logic::document::PreparedDocument<'data>,
    pub assets: &'a BTreeMap<AssetRef, FrameAsset<'a>>,
    pub visible: BTreeMap<&'a str, bool>,
    pub preview: bool,
}

impl ScrollState {
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn cancel_drag(&mut self) {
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
