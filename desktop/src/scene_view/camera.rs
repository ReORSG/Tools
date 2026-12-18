use eframe::egui;
use scene_logic::geometry::{SCENE_HEIGHT, SCENE_WIDTH, Viewport};
use scene_logic::{
    document::{FrameAsset, PreparedDocument},
    edit::{AssetRef, Kind},
};
use std::collections::BTreeMap;
use tools_core::editor_camera;

pub(super) fn extent(
    reference: &AssetRef,
    prepared: &PreparedDocument<'_>,
    assets: &BTreeMap<AssetRef, FrameAsset<'_>>,
) -> Option<tools_core::editor_snap::Extent> {
    let bounds = assets.get(reference)?.local_bounds;
    let record = prepared.layout.nodes.get(reference)?.data;
    let scale = if reference.parts().0 == Kind::Window {
        [1.0; 2]
    } else {
        [
            record["sx"].as_f64().unwrap_or(1.0),
            record["sy"].as_f64().unwrap_or(1.0),
        ]
    };
    Some((
        [
            bounds.origin[0],
            bounds.origin[1],
            bounds.origin[0] + bounds.size[0],
            bounds.origin[1] + bounds.size[1],
        ],
        scale,
    ))
}

pub(super) struct Camera {
    zoom: f64,
    pan: [f64; 2],
    origin: Option<([f64; 2], egui::Pos2)>,
    snap: bool,
    align: bool,
    gap: bool,
    step: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: [0.0; 2],
            origin: None,
            snap: true,
            align: true,
            gap: true,
            step: 1.0,
        }
    }
}

impl Camera {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("−").clicked() {
                self.zoom = editor_camera::zoom(self.zoom, 0);
            }
            if ui.button("＋").clicked() {
                self.zoom = editor_camera::zoom(self.zoom, 1);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if ui.button("表示位置を戻す").clicked() {
                *self = Self::default();
            }
            ui.label("中ボタンで移動");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.snap, "スナップ");
            ui.checkbox(&mut self.align, "整列");
            ui.checkbox(&mut self.gap, "等間隔");
            ui.add(
                egui::DragValue::new(&mut self.step)
                    .range(1.0..=1280.0)
                    .prefix("グリッド "),
            );
        });
    }

    pub(super) fn spawn_position(&self, position: [f64; 2]) -> [f64; 2] {
        let step = if self.snap { self.step } else { 1.0 };
        // New placement = nearest grid coordinate, clamped to the Scene extent.
        std::array::from_fn(|axis| {
            let half = [SCENE_WIDTH, SCENE_HEIGHT][axis] / 2.0;
            (tools_core::editor_snap::round_editor(position[axis] / step) * step).clamp(-half, half)
        })
    }

    pub(super) fn snap_position(
        &self,
        position: [f64; 2],
        extent: tools_core::editor_snap::Extent,
        peers: &[tools_core::editor_snap::Peer],
    ) -> [f64; 4] {
        if !self.snap {
            return [position[0], position[1], f64::NAN, f64::NAN];
        }
        tools_core::editor_snap::snap(
            position,
            self.step,
            self.zoom,
            [SCENE_WIDTH, SCENE_HEIGHT],
            [self.align, self.gap],
            extent,
            peers,
        )
        .unwrap_or([position[0], position[1], f64::NAN, f64::NAN])
    }

    pub(super) fn view(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        base: Viewport,
    ) -> Viewport {
        if response.hovered() {
            let wheel = ui.input_mut(|input| {
                let delta = input.smooth_scroll_delta.y;
                input.smooth_scroll_delta.y = 0.0;
                delta
            });
            if wheel != 0.0 {
                self.zoom = editor_camera::zoom(self.zoom, if wheel > 0.0 { 3 } else { 2 });
            }
        }
        if response.drag_started_by(egui::PointerButton::Middle)
            && let Some(start) = ui.input(|input| input.pointer.press_origin())
        {
            self.origin = Some((self.pan, start));
        }
        if (response.dragged_by(egui::PointerButton::Middle)
            || response.drag_stopped_by(egui::PointerButton::Middle))
            && let Some((origin, start)) = self.origin
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            let delta = point - start;
            self.pan = [
                editor_camera::pan(
                    origin[0],
                    f64::from(delta.x),
                    base.size[0],
                    self.zoom,
                    SCENE_WIDTH,
                ),
                editor_camera::pan(
                    origin[1],
                    f64::from(delta.y),
                    base.size[1],
                    self.zoom,
                    SCENE_HEIGHT,
                ),
            ];
        }
        if !ui.input(|input| input.pointer.button_down(egui::PointerButton::Middle)) {
            self.origin = None;
        }
        // The camera scales about the fitted scene center and translates by pan × fitted scale × zoom.
        let scale = base.scale * self.zoom;
        let center = std::array::from_fn(|axis| base.center[axis] + self.pan[axis] * scale);
        let size = base.size.map(|extent| extent * self.zoom);
        Viewport {
            scale,
            center,
            origin: std::array::from_fn(|axis| center[axis] - size[axis] / 2.0),
            size,
        }
    }
}
