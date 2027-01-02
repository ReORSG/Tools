use crate::scene_view::{
    AssetRef, BTreeMap, Draft, FrameAsset, Value, Viewport,
    canvas::{camera, handles, scroll},
    commands::layers,
    egui, scene,
};
use layers::Layers;
use scene_logic::{
    document::{PreparedDocument, SceneFrame},
    scroll::ScrollPosition,
};

#[derive(Default)]
pub(in crate::scene_view) struct Gestures {
    pub(in crate::scene_view) drag_start: Option<egui::Pos2>,
    pub(in crate::scene_view) dragging: bool,
    pub(in crate::scene_view) camera: camera::Camera,
    pub(in crate::scene_view) handles: handles::Handles,
    pub(in crate::scene_view) marquee_start: Option<egui::Pos2>,
    pub(in crate::scene_view) move_scroll_frames: bool,
    pub(in crate::scene_view) frame_drag: scroll::FrameDrag,
}
#[derive(Clone, Copy)]
pub(in crate::scene_view) struct Canvas<'a> {
    pub prepared: &'a PreparedDocument<'a>,
    pub assets: &'a BTreeMap<AssetRef, FrameAsset<'a>>,
    pub visible: &'a std::collections::BTreeSet<String>,
    pub view: Viewport,
    pub response: &'a egui::Response,
    pub painter: &'a egui::Painter,
}
impl Canvas<'_> {
    pub(super) fn snap_peers(
        &self,
        exclude: impl Fn(&AssetRef) -> bool,
        offsets: &BTreeMap<&str, [f64; 2]>,
    ) -> Vec<tools_core::editor_snap::Peer> {
        let Self {
            prepared,
            visible,
            assets,
            ..
        } = *self;
        prepared
            .layout
            .layers
            .iter()
            .filter(|peer| {
                !exclude(peer)
                    && visible.contains(peer.as_str())
                    && prepared.layout.nodes[*peer].owner.is_none()
            })
            .filter_map(|peer| {
                let record = prepared.layout.nodes[peer].data;
                let [dx, dy] = offsets.get(peer.as_str()).copied().unwrap_or_default();
                // Displayed center = original center + (-scroll_x, +scroll_y).
                Some((
                    [record["px"].as_f64()? - dx, record["py"].as_f64()? + dy],
                    camera::extent(peer, prepared, assets)?,
                ))
            })
            .collect()
    }

    pub(super) fn draw_guides(&self, [guide_x, guide_y]: [f64; 2]) {
        let Self {
            response,
            painter,
            view,
            ..
        } = *self;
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
}

impl Gestures {
    pub(in crate::scene_view) fn handles(
        &mut self,
        ui: &mut egui::Ui,
        canvas: &Canvas<'_>,
        root: &std::path::Path,
        layers: &mut Layers,
        value: &mut std::borrow::Cow<'_, Value>,
        status: &mut String,
    ) -> (bool, bool) {
        let Canvas {
            prepared,
            assets,
            view,
            response,
            painter,
            ..
        } = *canvas;
        self.camera.draw_grid(painter, response.rect, view);
        let (scroll_frame_active, scroll_frame_changed) =
            self.frame_drag.show(canvas, self.move_scroll_frames, value);
        let (handle_active, handle_changed) = layers
            .selected
            .as_ref()
            .and_then(|reference| {
                if layers.locked.contains(reference) {
                    self.handles = Default::default();
                    return None;
                }
                if scroll_frame_active || reference.parts().0 == scene_logic::edit::Kind::Background
                {
                    return None;
                }
                let asset = assets.get(reference)?;
                let transform = *prepared.matrices.get(reference)?;
                let record = scene::record(value.to_mut(), reference, &prepared.layout)?;
                Some(self.handles.show(
                    ui,
                    handles::Frame {
                        reference,
                        bounds: asset.local_bounds,
                        transform,
                        view,
                        response,
                        painter,
                        root,
                        resources_ready: asset.enabled,
                    },
                    record,
                    status,
                ))
            })
            .unwrap_or_default();
        if handle_active || scroll_frame_active {
            layers.drag_origins.clear();
            self.drag_start = None;
        }
        self.dragging = (handle_active || scroll_frame_active)
            && ui.input(|input| input.pointer.primary_down());

        (
            handle_active || scroll_frame_active,
            handle_changed || scroll_frame_changed,
        )
    }
    pub(in crate::scene_view) fn select(
        &mut self,
        ui: &egui::Ui,
        canvas: &Canvas<'_>,
        layers: &mut Layers,
        value: &mut std::borrow::Cow<'_, Value>,
        frame: &SceneFrame<'_>,
    ) {
        let Canvas {
            prepared,
            visible,
            view,
            response,
            ..
        } = *canvas;
        if (response.clicked()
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
                    layers.selected_roots.clear();
                    layers.selected = None;
                }
                self.marquee_start = Some(start);
                layers.drag_origins.clear();
                self.drag_start = None;
            } else {
                let preserve = (response.secondary_clicked() || response.drag_started())
                    && hit
                        .as_ref()
                        .is_some_and(|reference| layers.selected_roots.contains(reference));
                let extend = response.clicked()
                    && ui.input(|input| input.modifiers.command || input.modifiers.shift);
                layers.selected = hit;
                if !preserve && !extend {
                    layers.selected_roots.clear();
                }
                if let Some(reference) = &layers.selected
                    && prepared.layout.nodes[reference].owner.is_none()
                    && prepared.layout.layers.contains(reference)
                {
                    if extend && layers.selected_roots.contains(reference) {
                        layers.selected_roots.remove(reference);
                        layers.selected = layers.selected_roots.last().cloned();
                    } else {
                        layers.selected_roots.insert(reference.clone());
                    }
                }
                layers.drag_origins.clear();
                self.drag_start = starting_drag.then_some(start);
                if layers
                    .selected
                    .as_ref()
                    .is_some_and(|reference| layers.locked.contains(reference))
                {
                    self.drag_start = None;
                    return;
                }
                let mut targets = layers.selected_roots.clone();
                if let Some(reference) = &layers.selected {
                    targets.insert(reference.clone());
                }
                for reference in targets.into_iter().filter(|reference| {
                    visible.contains(reference.as_str()) && !layers.locked.contains(reference)
                }) {
                    if let Some(position) =
                        scene::record(value.to_mut(), &reference, &prepared.layout).and_then(
                            |record| Some([record["px"].as_f64()?, record["py"].as_f64()?]),
                        )
                    {
                        layers.drag_origins.insert(reference, position);
                    }
                }
            }
        }
    }
    pub(in crate::scene_view) fn marquee(
        &mut self,
        ui: &egui::Ui,
        canvas: &Canvas<'_>,
        layers: &mut Layers,
        positions: &BTreeMap<&str, ScrollPosition>,
    ) {
        let Canvas {
            prepared,
            assets,
            visible,
            view,
            response,
            painter,
        } = *canvas;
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
                        layers.selected_roots.insert(reference.clone());
                        layers.selected = Some(reference.clone());
                    }
                }
                self.marquee_start = None;
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.marquee_start = None;
        }
    }
    pub(in crate::scene_view) fn drag(
        &mut self,
        ui: &egui::Ui,
        canvas: &Canvas<'_>,
        layers: &mut Layers,
        draft: &mut Draft,
        status: &mut String,
        captured: bool,
    ) {
        layers
            .drag_origins
            .retain(|reference, _| !layers.locked.contains(reference));
        let Canvas {
            prepared,
            assets,
            view,
            response,
            ..
        } = *canvas;
        if !captured
            && (response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary))
            && !layers.drag_origins.is_empty()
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
            if let Some(reference) = &layers.selected
                && let Some(origin) = layers.drag_origins.get(reference)
                && let Some(extent) = camera::extent(reference, prepared, assets)
            {
                let peers = canvas.snap_peers(
                    |peer| layers.drag_origins.contains_key(peer),
                    &BTreeMap::new(),
                );
                let [x, y, guide_x, guide_y] = self.camera.snap_position(
                    [origin[0] + delta[0], origin[1] + delta[1]],
                    extent,
                    &peers,
                );
                delta = [x - origin[0], y - origin[1]];
                canvas.draw_guides([guide_x, guide_y]);
            }
            let mut moved = draft.value.as_ref().clone();
            let result = (|| -> Result<(), String> {
                for (reference, origin) in &layers.drag_origins {
                    let record = scene::record(&mut moved, reference, &prepared.layout)
                        .ok_or("Selected asset disappeared")?;
                    // Every selected asset moves by the same snapped displacement.
                    scene::move_asset(record, [origin[0] + delta[0], origin[1] + delta[1]])?;
                }
                Ok(())
            })();
            match result {
                Ok(()) => {
                    draft.value = std::borrow::Cow::Owned(moved);
                    draft.changed = true;
                }
                Err(error) => *status = error,
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.drag_start = None;
            layers.drag_origins.clear();
        }
    }
}
