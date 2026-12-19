use super::*;
use scene_logic::{asset::PathUse, document::image_source, edit::Kind, uv::TextureSize};
use serde_json::json;

const EDGES: [&str; 4] = ["left", "right", "top", "bottom"];
const EDGE_LABELS: [&str; 4] = ["左", "右", "上", "下"];

#[derive(Default)]
pub(super) struct WindowEditor {
    requested: bool,
    draft: Option<Draft>,
    edge_picker: material_picker::MaterialPicker,
    edge_target: Option<&'static str>,
}

struct Draft {
    reference: AssetRef,
    value: Value,
    source: egui::TextureHandle,
    uv: egui::Rect,
    extent: [u32; 2],
    rendered: Option<Value>,
    preview: Option<egui::TextureHandle>,
    guide: Option<usize>,
    error: String,
}

impl WindowEditor {
    pub(super) fn request_open(&mut self) {
        self.requested = true;
    }
    pub(super) fn active(&self) -> bool {
        self.requested || self.draft.is_some()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        reference: &AssetRef,
        record: &mut Value,
        status: &mut String,
    ) -> bool {
        let clicked = ui.button("スライス画像の分割線・完成プレビュー").clicked();
        if std::mem::take(&mut self.requested) || clicked {
            self.edge_picker.close();
            self.edge_target = None;
            match Draft::open(ui.ctx(), root, reference, record) {
                Ok(draft) => self.draft = Some(draft),
                Err(error) => *status = error,
            }
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        if draft.reference != *reference {
            self.draft = None;
            self.edge_picker.close();
            self.edge_target = None;
            return false;
        }
        let response =
            egui::Modal::new(egui::Id::new("scene-window-slices")).show(ui.ctx(), |ui| {
                ui.heading("スライス画像の分割線・完成プレビュー");
                draft.fields(ui);
                if let Some(edge) = draft.edge_fields(ui) {
                    let current = draft.value["edge_files"][edge]
                        .as_str()
                        .or_else(|| draft.value["file"].as_str())
                        .unwrap_or_default();
                    self.edge_picker.begin(root, Kind::Window, current);
                    self.edge_target = Some(edge);
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.strong("元画像・分割線");
                        draft.source_view(ui);
                    });
                    ui.vertical(|ui| {
                        ui.strong("完成プレビュー");
                        draft.update_preview(ui.ctx(), root);
                        if let Some(texture) = &draft.preview {
                            let size = fit(texture.size(), [360.0, 260.0]);
                            ui.image((texture.id(), size));
                            ui.label(format!("{} × {} px", texture.size()[0], texture.size()[1]));
                        }
                    });
                });
                if !draft.error.is_empty() {
                    ui.colored_label(egui::Color32::LIGHT_RED, &draft.error);
                }
                ui.horizontal(|ui| {
                    (
                        ui.add_enabled(
                            draft.preview.is_some() && draft.error.is_empty(),
                            egui::Button::new("適用"),
                        )
                        .clicked(),
                        ui.button("キャンセル").clicked(),
                    )
                })
                .inner
            });
        let picking = self.edge_picker.active();
        if let Some(choice) = self.edge_picker.show(ui, root)
            && let Some(edge) = self.edge_target.take()
        {
            draft.value["edge_files"][edge] = json!(choice.path);
            ui.ctx().request_repaint();
        }
        if response.inner.0 {
            for key in ["size", "slice", "slice_mode", "fill", "alpha"] {
                if let Some(value) = draft.value.get(key) {
                    record[key] = value.clone();
                }
            }
            if let Some(files) = draft.value.get("edge_files") {
                record["edge_files"] = files.clone();
            } else {
                record.as_object_mut().unwrap().shift_remove("edge_files");
            }
            self.draft = None;
            self.edge_picker.close();
            self.edge_target = None;
            status.clear();
            return true;
        }
        if response.inner.1 || !picking && response.should_close() {
            self.draft = None;
            self.edge_picker.close();
            self.edge_target = None;
        }
        false
    }
}

impl Draft {
    fn open(
        ctx: &egui::Context,
        root: &std::path::Path,
        reference: &AssetRef,
        record: &Value,
    ) -> Result<Self, String> {
        let (pixels, uv) = scene::image(
            root,
            image_source(record, PathUse::Runtime, false).map_err(|error| format!("{error:?}"))?,
        )?;
        let size =
            TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid texture size")?;
        let extent = uv.pixels(size).ok_or("Invalid window crop")?.size();
        let [u0, v0, u1, v1] = uv.edges().map(|v| v as f32);
        let source = ctx.load_texture(
            "window-source",
            egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
            egui::TextureOptions::LINEAR,
        );
        Ok(Self {
            reference: reference.clone(),
            value: record.clone(),
            source,
            uv: egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
            extent,
            rendered: None,
            preview: None,
            guide: None,
            error: String::new(),
        })
    }

    fn active_edges(&self) -> [bool; 4] {
        match self.value["slice_mode"].as_str() {
            Some("horizontal") => [true, true, false, false],
            Some("vertical") => [false, false, true, true],
            _ => [true; 4],
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui) {
        let previous = self.value["slice_mode"].as_str().unwrap_or("nine");
        let mut mode = previous.to_owned();
        ui.horizontal(|ui| {
            for (value, label) in [
                ("nine", "9スライス"),
                ("horizontal", "左右3スライス"),
                ("vertical", "上下3スライス"),
            ] {
                ui.selectable_value(&mut mode, value.to_owned(), label);
            }
        });
        if mode != previous {
            self.value["slice_mode"] = json!(mode);
            self.value
                .as_object_mut()
                .unwrap()
                .shift_remove("edge_files");
            for (index, active) in self.active_edges().into_iter().enumerate() {
                let key = EDGES[index];
                if !active {
                    self.value["slice"][key] = json!(0);
                } else if self.value["slice"][key].as_u64().unwrap_or(0) == 0 {
                    // Existing editor defaults to one fifth of the source extent,
                    // constrained by the base and scaled size with a center pixel.
                    let axis = index / 2;
                    let source = f64::from(self.extent[axis]);
                    let base = self.base(axis);
                    let scaled = (base * self.scale(axis)).round_ties_even();
                    let border = (source / 5.0)
                        .floor()
                        .min(((source.min(base).min(scaled) - 1.0) / 2.0).floor())
                        .max(1.0);
                    self.value["slice"][key] = json!(border as u32);
                }
            }
        }
        egui::Grid::new("window-slice-fields").show(ui, |ui| {
            for (key, label) in [("width", "基本幅"), ("height", "基本高さ")] {
                let mut value = self.value["size"][key].as_u64().unwrap_or(1);
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .prefix(format!("{label} "))
                            .range(1..=8192),
                    )
                    .changed()
                {
                    self.value["size"][key] = json!(value);
                }
            }
            ui.end_row();
            for (index, active) in self.active_edges().into_iter().enumerate() {
                if active {
                    let mut value = self.value["slice"][EDGES[index]].as_u64().unwrap_or(1);
                    if ui
                        .add(
                            egui::DragValue::new(&mut value)
                                .prefix(format!("{} ", EDGE_LABELS[index]))
                                .range(1..=8192),
                        )
                        .changed()
                    {
                        self.value["slice"][EDGES[index]] = json!(value);
                    }
                }
                if index % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        let mut fill = self.value["fill"].as_str().unwrap_or("repeat").to_owned();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut fill, "repeat".into(), "繰り返し");
            ui.selectable_value(&mut fill, "stretch".into(), "伸長");
        });
        self.value["fill"] = json!(fill);
    }

    fn edge_fields(&mut self, ui: &mut egui::Ui) -> Option<&'static str> {
        let edges = match self.value["slice_mode"].as_str() {
            Some("horizontal") => [0, 1],
            Some("vertical") => [2, 3],
            _ => return None,
        };
        let mut selected = None;
        ui.label("端の画像（任意）");
        for index in edges {
            let key = EDGES[index];
            ui.horizontal(|ui| {
                ui.label(EDGE_LABELS[index]);
                if ui.button("別画像を選択").clicked() {
                    selected = Some(key);
                }
                if self.value["edge_files"][key].is_string() && ui.button("元画像に戻す").clicked()
                {
                    let files = self.value["edge_files"].as_object_mut().unwrap();
                    files.shift_remove(key);
                    if files.is_empty() {
                        self.value
                            .as_object_mut()
                            .unwrap()
                            .shift_remove("edge_files");
                    }
                }
                let path = self.value["edge_files"][key]
                    .as_str()
                    .unwrap_or("元画像の分割範囲");
                ui.add(egui::Label::new(path.rsplit('/').next().unwrap_or(path)).truncate())
                    .on_hover_text(path);
            });
        }
        selected
    }

    fn base(&self, axis: usize) -> f64 {
        self.value["size"][["width", "height"][axis]]
            .as_f64()
            .unwrap_or(1.0)
    }
    fn scale(&self, axis: usize) -> f64 {
        self.value[["sx", "sy"][axis]].as_f64().unwrap_or(1.0)
    }

    fn source_view(&mut self, ui: &mut egui::Ui) {
        let size = fit(self.extent.map(|n| n as usize), [360.0, 260.0]);
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        painter.image(
            self.source.id(),
            response.rect,
            self.uv,
            egui::Color32::WHITE,
        );
        let guides: Vec<_> = self
            .active_edges()
            .into_iter()
            .enumerate()
            .filter_map(|(index, active)| {
                if !active {
                    return None;
                }
                let axis = index / 2;
                let edge = self.value["slice"][EDGES[index]].as_f64().unwrap_or(0.0);
                let extent = f64::from(self.extent[axis]);
                let position = if index.is_multiple_of(2) {
                    edge
                } else {
                    extent - edge
                };
                Some((
                    index,
                    (position / extent) as f32 * size[axis] + response.rect.min[axis],
                ))
            })
            .collect();
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(start) = ui.input(|input| input.pointer.press_origin())
        {
            self.guide = guides
                .iter()
                .filter_map(|(index, coordinate)| {
                    let distance = (start[index / 2] - coordinate).abs();
                    (distance <= 14.0).then_some((*index, distance))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(index, _)| index);
        }
        if (response.dragged_by(egui::PointerButton::Primary)
            || response.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(index) = self.guide
            && let Some(point) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            let axis = index / 2;
            let extent = f64::from(self.extent[axis]);
            // Source coordinate = pointer displacement × source extent / display extent.
            let coordinate =
                f64::from(point[axis] - response.rect.min[axis]) * extent / f64::from(size[axis]);
            let edge = if index.is_multiple_of(2) {
                coordinate
            } else {
                extent - coordinate
            };
            // Limit = min(source, base, scaled size) - opposite border - one center pixel.
            let base = self.base(axis);
            let opposite = self.value["slice"][EDGES[index ^ 1]]
                .as_f64()
                .unwrap_or(1.0)
                .max(1.0);
            let limit = (extent
                .min(base)
                .min((base * self.scale(axis)).round_ties_even())
                - opposite
                - 1.0)
                .floor();
            if limit >= 1.0 {
                self.value["slice"][EDGES[index]] =
                    json!(tools_core::editor_snap::round_editor(edge).clamp(1.0, limit) as u32);
            }
        }
        if !ui.input(|input| input.pointer.primary_down()) {
            self.guide = None;
        }
        for (index, _) in guides {
            let axis = index / 2;
            let extent = f64::from(self.extent[axis]);
            let edge = self.value["slice"][EDGES[index]].as_f64().unwrap_or(0.0);
            let position = if index.is_multiple_of(2) {
                edge
            } else {
                extent - edge
            };
            let coordinate = (position / extent) as f32 * size[axis] + response.rect.min[axis];
            let points = if index < 2 {
                [
                    egui::pos2(coordinate, response.rect.top()),
                    egui::pos2(coordinate, response.rect.bottom()),
                ]
            } else {
                [
                    egui::pos2(response.rect.left(), coordinate),
                    egui::pos2(response.rect.right(), coordinate),
                ]
            };
            painter.line_segment(points, egui::Stroke::new(1.5, egui::Color32::YELLOW));
        }
    }

    fn update_preview(&mut self, ctx: &egui::Context, root: &std::path::Path) {
        if self.rendered.as_ref() == Some(&self.value) {
            return;
        }
        self.rendered = Some(self.value.clone());
        match scene::resolve_visual(root, Kind::Window, &self.value, 0) {
            Ok(Some(image)) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    image.pixels.size.map(|n| n as usize),
                    &image.pixels.rgba,
                );
                if let Some(preview) = &mut self.preview {
                    preview.set(color, egui::TextureOptions::LINEAR);
                } else {
                    self.preview = Some(ctx.load_texture(
                        "window-preview",
                        color,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                self.error.clear();
            }
            Ok(None) => {
                self.preview = None;
                self.error = "スライス画像を描画できません".into();
            }
            Err(error) => {
                self.preview = None;
                self.error = error;
            }
        }
    }
}

fn fit(size: [usize; 2], available: [f32; 2]) -> egui::Vec2 {
    let size = egui::vec2(size[0] as f32, size[1] as f32);
    // Fit with uniform scaling while preserving the image aspect ratio.
    size * (available[0] / size.x).min(available[1] / size.y).min(8.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slice_preview_uses_the_authored_dimensions_and_mode() {
        let root = std::env::temp_dir().join(format!("tools-slice-editor-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/ui")).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        std::fs::write(root.join("assets/ui/test.png"), png).unwrap();
        let ctx = egui::Context::default();
        let reference = AssetRef::parse("ui.window.test").unwrap();
        let value = json!({"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0,"size":{"width":12,"height":8},"slice":{"left":1,"right":1,"top":1,"bottom":1},"fill":"repeat","alpha":"source","slice_mode":"nine"});
        let mut draft = Draft::open(&ctx, &root, &reference, &value).unwrap();
        draft.update_preview(&ctx, &root);
        assert!(draft.error.is_empty(), "{}", draft.error);
        assert_eq!(draft.preview.as_ref().unwrap().size(), [12, 8]);
        draft.value["slice_mode"] = json!("horizontal");
        draft.value["slice"]["top"] = json!(0);
        draft.value["slice"]["bottom"] = json!(0);
        draft.value["size"]["width"] = json!(20);
        draft.update_preview(&ctx, &root);
        assert!(draft.error.is_empty(), "{}", draft.error);
        assert_eq!(draft.preview.as_ref().unwrap().size(), [20, 8]);
        let colors = [[255, 0, 0, 255], [0, 0, 255, 255]];
        for (name, color) in ["left", "right"].into_iter().zip(colors) {
            let (_, png) = tools_platform::invoke(
                &json!({"root":root,"operation":"image_encode","dimensions":[2,3]}),
                color.repeat(6).as_slice(),
            )
            .unwrap();
            std::fs::write(root.join(format!("assets/ui/{name}.png")), png).unwrap();
        }
        draft.value["edge_files"] =
            json!({"left":"./assets/ui/left.png","right":"./assets/ui/right.png"});
        let image = scene::resolve_visual(&root, Kind::Window, &draft.value, 0)
            .unwrap()
            .unwrap();
        assert_eq!(&image.pixels.rgba[..4], &colors[0]);
        assert_eq!(&image.pixels.rgba[4..8], &[255; 4]);
        assert_eq!(&image.pixels.rgba[76..80], &colors[1]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
