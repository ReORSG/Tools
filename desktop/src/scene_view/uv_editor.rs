use super::*;
#[path = "../../../rust/editor_uv.rs"]
mod editor_uv;
use editor_uv::{DRAW, HANDLE_TOLERANCE, MOVE, UvDrag, edited_rect, handle_points};
use scene_logic::{
    asset::PathUse,
    document::image_source,
    uv::{PixelRect, TextureSize, UvRect},
};

#[derive(Default)]
pub(super) struct UvEditor {
    draft: Option<Draft>,
    open_requested: Option<String>,
}

struct Draft {
    path: String,
    original: Value,
    texture: egui::TextureHandle,
    size: TextureSize,
    edges: [f64; 4],
    drag: Option<UvDrag>,
    pixel_error: bool,
    zoom: f32,
    force_draw: bool,
}

fn sources(value: &Value, prefix: &str, output: &mut Vec<String>) {
    if value.get("uv").is_some() && value.get("file").is_some() {
        output.push(prefix.to_owned());
    }
    if let Some(fields) = value.as_object() {
        for (key, child) in fields {
            let key = key.replace('~', "~0").replace('/', "~1");
            sources(child, &format!("{prefix}/{key}"), output);
        }
    }
}

impl UvEditor {
    pub(super) fn request_first(&mut self, record: &Value, optional_uv: bool) {
        self.open_requested = Self::paths(record, optional_uv).into_iter().next();
    }
    pub(super) fn request_menu(&mut self, ui: &mut egui::Ui, record: &Value, optional_uv: bool) {
        for path in Self::paths(record, optional_uv) {
            let label = if path.is_empty() {
                "画像".to_owned()
            } else {
                path.clone()
            };
            if ui.button(label).clicked() {
                self.open_requested = Some(path);
                ui.close_menu();
            }
        }
    }

    fn paths(record: &Value, optional_uv: bool) -> Vec<String> {
        let mut paths = Vec::new();
        sources(record, "", &mut paths);
        if optional_uv && record.get("file").is_some() && record.get("uv").is_none() {
            paths.insert(0, String::new());
        }
        paths
    }

    pub(super) fn active(&self) -> bool {
        self.draft.is_some()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        record: &mut Value,
        optional_uv: bool,
        status: &mut String,
    ) -> bool {
        let requested = self.open_requested.take();
        let paths = Self::paths(record, optional_uv);
        for path in paths {
            let label = if path.is_empty() {
                "UV編集".to_owned()
            } else {
                format!("UV編集 {path}")
            };
            if (ui.button(label).clicked() || requested.as_ref() == Some(&path))
                && let Some(source) = record.pointer(&path)
            {
                let result = (|| {
                    let (pixels, uv) = scene::image(
                        root,
                        image_source(source, PathUse::Runtime, !optional_uv || !path.is_empty())
                            .map_err(|e| format!("{e:?}"))?,
                    )?;
                    let size = TextureSize::new(pixels.size[0], pixels.size[1])
                        .ok_or("Invalid texture size")?;
                    let texture = ui.ctx().load_texture(
                        "UV source",
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|n| n as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions::NEAREST,
                    );
                    Ok::<_, String>(Draft {
                        path,
                        original: source.clone(),
                        texture,
                        size,
                        edges: uv.edges(),
                        drag: None,
                        pixel_error: false,
                        zoom: 1.0,
                        force_draw: false,
                    })
                })();
                match result {
                    Ok(draft) => self.draft = Some(draft),
                    Err(error) => *status = error,
                }
            }
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        if record.pointer(&draft.path) != Some(&draft.original) {
            self.draft = None;
            return false;
        }
        let response = egui::Modal::new(egui::Id::new("scene-uv-editor")).show(ui.ctx(), |ui| {
            ui.heading("素材 UV 編集");
            draft.fields(ui);
            ui.horizontal(|ui| {
                if ui.button("拡大").clicked() {
                    draft.zoom = (draft.zoom * 1.5).min(8.0);
                }
                if ui.button("縮小").clicked() {
                    draft.zoom = (draft.zoom / 1.5).max(1.0);
                }
                if ui.button("全体表示").clicked() {
                    draft.zoom = 1.0;
                }
                ui.toggle_value(&mut draft.force_draw, "範囲を描き直す");
            });
            egui::ScrollArea::both()
                .max_width(480.0)
                .max_height(360.0)
                .show(ui, |ui| draft.preview(ui));
            draft.crop_preview(ui);
            let valid = !draft.pixel_error
                && UvRect::new(draft.edges)
                    .and_then(|uv| uv.pixels(draft.size))
                    .is_some();
            if !valid {
                ui.label("有効な切り出し範囲を指定してください。");
            }
            ui.horizontal(|ui| {
                let apply = ui.add_enabled(valid, egui::Button::new("適用")).clicked();
                let cancel = ui.button("キャンセル").clicked();
                (apply, cancel)
            })
            .inner
        });
        let (apply, cancel) = response.inner;
        if apply
            && let Some(source) = record.pointer_mut(&draft.path)
            && let Some(uv) = UvRect::new(draft.edges)
                .and_then(|uv| uv.pixels(draft.size))
                .and_then(|rect| rect.authored_uv(draft.size))
        {
            let [u0, v0, u1, v1] = uv.edges();
            source["uv"] = serde_json::json!({"u0":u0,"v0":v0,"u1":u1,"v1":v1});
            self.draft = None;
            return true;
        }
        if cancel || response.should_close() {
            self.draft = None;
        }
        false
    }
}

impl Draft {
    fn fields(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (key, edge) in ["u0", "v0", "u1", "v1"].into_iter().zip(&mut self.edges) {
                ui.label(key);
                if ui
                    .add(egui::DragValue::new(edge).speed(0.001).range(0.0..=1.0))
                    .changed()
                {
                    self.pixel_error = false;
                }
            }
        });
        if let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size)) {
            let [mut x, mut y] = rect.origin();
            let [mut w, mut h] = rect.size();
            let changed = ui
                .horizontal(|ui| {
                    let mut changed = false;
                    for (key, number) in [
                        ("x", &mut x),
                        ("y", &mut y),
                        ("幅", &mut w),
                        ("高さ", &mut h),
                    ] {
                        ui.label(key);
                        changed |= ui.add(egui::DragValue::new(number)).changed();
                    }
                    changed
                })
                .inner;
            if changed {
                if let Some(uv) = PixelRect::new([x, y], [w, h], self.size)
                    .and_then(|rect| rect.authored_uv(self.size))
                {
                    self.edges = uv.edges();
                    self.pixel_error = false;
                } else {
                    self.pixel_error = true;
                }
            }
        }
        if ui.button("画像全体").clicked() {
            self.edges = UvRect::FULL.edges();
            self.pixel_error = false;
        }
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let [w, h] = self.size.extent();
        let size = egui::vec2(w as f32, h as f32);
        let fit = (480.0 / size.x).min(360.0 / size.y).min(1.0);
        let (response, painter) =
            ui.allocate_painter(size * fit * self.zoom, egui::Sense::click_and_drag());
        if response.hovered() && ui.input(|i| i.modifiers.command || i.modifiers.alt) {
            let scroll = ui.input_mut(|i| {
                let y = i.smooth_scroll_delta.y;
                i.smooth_scroll_delta.y = 0.0;
                y
            });
            if scroll != 0.0 {
                self.zoom = (self.zoom * if scroll > 0.0 { 1.25 } else { 0.8 }).clamp(1.0, 8.0);
            }
        }
        painter.image(
            self.texture.id(),
            response.rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        self.drag_selection(&response);
        if let Some(uv) = UvRect::new(self.edges) {
            let [u0, v0, u1, v1] = uv.edges();
            let rect = egui::Rect::from_min_max(
                response.rect.min + response.rect.size() * egui::vec2(u0 as f32, v0 as f32),
                response.rect.min + response.rect.size() * egui::vec2(u1 as f32, v1 as f32),
            );
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(2.0, egui::Color32::YELLOW),
                egui::StrokeKind::Inside,
            );
            if let Some(pixel) = uv.pixels(self.size) {
                for point in handle_points(pixel) {
                    painter.circle_filled(
                        response.rect.min
                            + response.rect.size()
                                * egui::vec2((point[0] / w) as f32, (point[1] / h) as f32),
                        3.0,
                        egui::Color32::YELLOW,
                    );
                }
            }
        }
    }

    fn crop_preview(&self, ui: &mut egui::Ui) {
        if let Some(uv) = UvRect::new(self.edges)
            .and_then(|uv| uv.pixels(self.size))
            .and_then(|rect| rect.normalized(self.size))
        {
            let [w, h] = self.size.extent();
            let [u0, v0, u1, v1] = uv.edges();
            let cropped = egui::vec2(((u1 - u0) * w) as f32, ((v1 - v0) * h) as f32);
            let scale = (240.0 / cropped.x).min(180.0 / cropped.y).min(1.0);
            ui.label(format!(
                "切り出し範囲 {} × {} px",
                cropped.x.round(),
                cropped.y.round()
            ));
            ui.add(egui::Image::new((self.texture.id(), cropped * scale)).uv(
                egui::Rect::from_min_max(
                    egui::pos2(u0 as f32, v0 as f32),
                    egui::pos2(u1 as f32, v1 as f32),
                ),
            ));
        }
    }

    fn drag_selection(&mut self, response: &egui::Response) {
        let [w, h] = self.size.extent();
        let pixel_at = |point: egui::Pos2| {
            // Pixel edge = rounded fraction of display extent × texture dimension.
            let unit = (point - response.rect.min) / response.rect.size();
            [
                (f64::from(unit.x.clamp(0.0, 1.0)) * w).round() as u32,
                (f64::from(unit.y.clamp(0.0, 1.0)) * h).round() as u32,
            ]
        };
        if let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| response.ctx.input(|input| input.pointer.interact_pos()))
        {
            if response.drag_started_by(egui::PointerButton::Primary)
                && let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            {
                let point = response
                    .ctx
                    .input(|input| input.pointer.press_origin())
                    .unwrap_or(pointer);
                let start = pixel_at(point);
                let mode = if self.force_draw {
                    DRAW
                } else {
                    handle_points(rect)
                        .iter()
                        .position(|handle| {
                            let screen = response.rect.min
                                + response.rect.size()
                                    * egui::vec2((handle[0] / w) as f32, (handle[1] / h) as f32);
                            let difference = point - screen;
                            f64::from(difference.x.abs()) <= HANDLE_TOLERANCE
                                && f64::from(difference.y.abs()) <= HANDLE_TOLERANCE
                        })
                        .unwrap_or_else(|| {
                            let [x, y] = rect.origin();
                            let [w, h] = rect.size();
                            if (x..=x + w).contains(&start[0]) && (y..=y + h).contains(&start[1]) {
                                MOVE
                            } else {
                                DRAW
                            }
                        })
                };
                self.force_draw = false;
                self.drag = Some(UvDrag {
                    texture: self.size,
                    rect,
                    start,
                    mode,
                });
            }
            if let Some(drag) = self.drag
                && (response.dragged_by(egui::PointerButton::Primary)
                    || response.drag_stopped_by(egui::PointerButton::Primary))
            {
                let [x, y] = pixel_at(pointer);
                if let Some(uv) =
                    edited_rect(drag, x, y).and_then(|rect| rect.authored_uv(self.size))
                {
                    self.edges = uv.edges();
                    self.pixel_error = false;
                }
            }
        }
        if !response.ctx.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_button_parts_are_discovered_without_plist_sources() {
        let source =
            serde_json::json!({"file":"./assets/a.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        let value = serde_json::json!({"state":{"idle":{"file":source["file"],"uv":source["uv"],"repeat":source},"pressed":{"source":{"type":"plist_sprite","plist":"./assets/a.plist","sprite":"a"}}}});
        let mut paths = Vec::new();
        sources(&value, "", &mut paths);
        assert_eq!(paths, ["/state/idle", "/state/idle/repeat"]);
    }
}
