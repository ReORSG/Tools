use crate::scene_view::{
    AssetRef, Value, egui,
    properties::{material_picker, uv_editor},
    scene,
};
use scene_logic::{asset::PathUse, document::image_source, edit::Kind, uv::TextureSize};
use serde_json::json;

const EDGES: [&str; 4] = ["left", "right", "top", "bottom"];
const EDGE_LABELS: [&str; 4] = ["左", "右", "上", "下"];

#[derive(Default)]
pub(in crate::scene_view) struct WindowEditor {
    requested: bool,
    draft: Option<Draft>,
    edge_picker: material_picker::MaterialPicker,
    edge_target: Option<&'static str>,
    uv_editor: uv_editor::UvEditor,
    uv_target: Option<&'static str>,
}

struct Draft {
    reference: AssetRef,
    value: Value,
    source: Option<egui::TextureHandle>,
    source_key: Option<Value>,
    saved_single: Option<Value>,
    saved_separate: Option<Value>,
    uv: egui::Rect,
    extent: [u32; 2],
    rendered: Option<Value>,
    preview: Option<egui::TextureHandle>,
    guide: Option<usize>,
    error: String,
}

impl WindowEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.requested || self.draft.is_some()
    }

    pub(in crate::scene_view) fn show(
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
            self.uv_target = None;
            self.uv_editor = Default::default();
            self.draft = Some(Draft::open(ui.ctx(), root, reference, record));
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
                draft.fields(ui, root);
                let (pick, uv) = draft.material_fields(ui);
                if let Some(edge) = pick {
                    let current = draft.part(edge)["file"].as_str().unwrap_or_default();
                    self.edge_picker.begin(root, Kind::Window, current);
                    self.edge_target = Some(edge);
                }
                if let Some(target) = uv {
                    self.uv_target = Some(target);
                    self.uv_editor = Default::default();
                }
                if let Some(target) = self.uv_target {
                    if draft.part(target).get("file").is_some() {
                        egui::CollapsingHeader::new("UV編集")
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(230.0)
                                    .show(ui, |ui| {
                                        self.uv_editor.show_inline(
                                            ui,
                                            root,
                                            target,
                                            draft.part_mut(target),
                                            false,
                                        );
                                    });
                                if ui.button("UV編集を閉じる").clicked() {
                                    self.uv_target = None;
                                }
                            });
                    } else {
                        self.uv_target = None;
                    }
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        if !draft.separate() {
                            ui.strong("元画像・分割線");
                            if let Err(error) = draft.load_source(ui.ctx(), root) {
                                ui.colored_label(egui::Color32::LIGHT_RED, error);
                            }
                            draft.source_view(ui);
                        }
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
            let record = draft.part_mut(edge);
            record["file"] = json!(choice.path);
            record.as_object_mut().unwrap().shift_remove("uv");
            self.uv_editor = Default::default();
            ui.ctx().request_repaint();
        }
        if response.inner.0 {
            if draft.value["slice_mode"] == "nine" {
                draft
                    .value
                    .as_object_mut()
                    .unwrap()
                    .shift_remove("slice_mode");
            }
            for key in [
                "size",
                "slice",
                "slice_mode",
                "fill",
                "alpha",
                "file",
                "uv",
                "slice_source_mode",
                "slice_sources",
                "edge_files",
            ] {
                if let Some(value) = draft.value.get(key) {
                    record[key] = value.clone();
                } else {
                    record.as_object_mut().unwrap().shift_remove(key);
                }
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
    ) -> Self {
        let mut draft = Self {
            reference: reference.clone(),
            value: record.clone(),
            source: None,
            source_key: None,
            saved_single: None,
            saved_separate: None,
            uv: egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            extent: [1, 1],
            rendered: None,
            preview: None,
            guide: None,
            error: String::new(),
        };
        if !draft.separate()
            && let Err(error) = draft.load_source(ctx, root)
        {
            draft.error = error;
        }
        draft
    }

    fn separate(&self) -> bool {
        self.value["slice_source_mode"] == "separate"
    }

    fn part(&self, key: &str) -> &Value {
        if key.is_empty() {
            &self.value
        } else {
            &self.value["slice_sources"][key]
        }
    }

    fn part_mut(&mut self, key: &str) -> &mut Value {
        if key.is_empty() {
            &mut self.value
        } else {
            &mut self.value["slice_sources"][key]
        }
    }

    fn load_source(&mut self, ctx: &egui::Context, root: &std::path::Path) -> Result<(), String> {
        let key = json!([self.value["file"], self.value["uv"]]);
        if self.source_key.as_ref() == Some(&key) && self.source.is_some() {
            return Ok(());
        }
        self.source = None;
        let (pixels, uv) = scene::image(
            root,
            image_source(&self.value, PathUse::Runtime, false).map_err(|e| format!("{e:?}"))?,
        )?;
        let size =
            TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("画像サイズが不正です。")?;
        self.extent = uv
            .pixels(size)
            .ok_or("ウィンドウ画像の切り出し範囲が不正です。")?
            .size();
        let [u0, v0, u1, v1] = uv.edges().map(|v| v as f32);
        self.uv = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));
        self.source = Some(ctx.load_texture(
            "window-source",
            egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
            egui::TextureOptions::LINEAR,
        ));
        self.source_key = Some(key);
        Ok(())
    }

    fn active_edges(&self) -> [bool; 4] {
        match self.value["slice_mode"].as_str() {
            Some("horizontal") => [true, true, false, false],
            Some("vertical") => [false, false, true, true],
            _ => [true; 4],
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui, root: &std::path::Path) {
        let mut background = self.value.get("background_color").is_some();
        if ui.checkbox(&mut background, "背景色を設定").changed() {
            if background {
                self.value["background_color"] = json!("#4F2B2C");
            } else if let Some(fields) = self.value.as_object_mut() {
                fields.shift_remove("background_color");
            }
        }
        if background {
            ui.horizontal_wrapped(|ui| {
                ui.label("背景色");
                super::details::color_field(ui, &mut self.value["background_color"]);
                ui.label("背景の角丸半径");
                let mut radius = self.value["border_radius"].as_f64().unwrap_or_default();
                if crate::widgets::numeric_input::drag(ui, &mut radius, |field| {
                    field.range(0.0..=f64::MAX).suffix(" px")
                })
                .changed()
                {
                    self.value["border_radius"] = json!(radius);
                }
            });
        }
        let previous = self.value["slice_mode"]
            .as_str()
            .unwrap_or("nine")
            .to_owned();
        let mut mode = previous.clone();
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
            if self.separate() && mode != "nine" {
                let [near, _, far] = self.part_keys();
                let parts = [
                    self.part(near).clone(),
                    self.part("center").clone(),
                    self.part(far).clone(),
                ];
                self.value["slice_mode"] = json!(mode);
                let [near, _, far] = self.part_keys();
                self.value["slice_sources"] =
                    json!({(near):parts[0],"center":parts[1],(far):parts[2]});
            } else {
                if self.separate() {
                    self.switch_to_single(ui.ctx(), root);
                }
                self.value["slice_mode"] = json!(mode);
                self.set_default_edges();
            }
        }
        if mode != "nine" {
            let separate = self.separate();
            ui.horizontal(|ui| {
                if ui.selectable_label(!separate, "1枚画像").clicked() && separate {
                    self.switch_to_single(ui.ctx(), root);
                }
                if ui.selectable_label(separate, "独立素材").clicked()
                    && !separate
                    && let Err(error) = self.switch_to_separate(root)
                {
                    self.error = error;
                }
            });
        }
        egui::Grid::new("window-slice-fields").show(ui, |ui| {
            for (key, label) in [("width", "基本幅"), ("height", "基本高さ")] {
                let mut value = self.value["size"][key].as_u64().unwrap_or(1);
                if crate::widgets::numeric_input::drag(ui, &mut value, |field| {
                    field.prefix(format!("{label} ")).range(1..=8192)
                })
                .changed()
                {
                    self.value["size"][key] = json!(value);
                }
            }
            ui.end_row();
            for (index, active) in self.active_edges().into_iter().enumerate() {
                if active && !self.separate() {
                    let mut value = self.value["slice"][EDGES[index]].as_u64().unwrap_or(1);
                    if crate::widgets::numeric_input::drag(ui, &mut value, |field| {
                        field
                            .prefix(format!("{} ", EDGE_LABELS[index]))
                            .range(1..=8192)
                    })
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

    fn part_keys(&self) -> [&'static str; 3] {
        if self.value["slice_mode"] == "vertical" {
            ["top", "center", "bottom"]
        } else {
            ["left", "center", "right"]
        }
    }

    fn material_fields(
        &mut self,
        ui: &mut egui::Ui,
    ) -> (Option<&'static str>, Option<&'static str>) {
        let mut selected = None;
        let mut uv = None;
        let keys = if self.separate() {
            self.part_keys().to_vec()
        } else {
            vec![""]
        };
        for key in keys {
            ui.horizontal(|ui| {
                ui.label(match key {
                    "left" => "左端",
                    "right" => "右端",
                    "top" => "上端",
                    "bottom" => "下端",
                    "center" => "中央",
                    _ => "元画像",
                });
                ui.push_id(key, |ui| {
                    if ui.button("画像を選択").clicked() {
                        selected = Some(key);
                    }
                    if ui
                        .add_enabled(
                            self.part(key)["file"].is_string(),
                            egui::Button::new("UV編集"),
                        )
                        .clicked()
                    {
                        uv = Some(key);
                    }
                });
                let path = self.part(key)["file"].as_str().unwrap_or("未設定");
                ui.add(egui::Label::new(path.rsplit('/').next().unwrap_or(path)).truncate())
                    .on_hover_text(path);
            });
        }
        (selected, uv)
    }

    fn set_default_edges(&mut self) {
        for (index, active) in self.active_edges().into_iter().enumerate() {
            let key = EDGES[index];
            if !active {
                self.value["slice"][key] = json!(0);
            } else if self.value["slice"][key].as_u64().unwrap_or(0) == 0 {
                // Border = min(one fifth source, half available pixels), with a center pixel reserved.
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

    fn switch_to_single(&mut self, ctx: &egui::Context, root: &std::path::Path) {
        self.saved_separate = Some(self.value.clone());
        let snapshot = self
            .saved_single
            .as_ref()
            .unwrap_or_else(|| self.part("center"))
            .clone();
        let restore_slices = snapshot["slice_mode"] == self.value["slice_mode"];
        let fields = self.value.as_object_mut().unwrap();
        fields.shift_remove("slice_sources");
        fields.shift_remove("slice_source_mode");
        fields.insert("file".into(), snapshot["file"].clone());
        if let Some(uv) = snapshot.get("uv") {
            fields.insert("uv".into(), uv.clone());
        }
        if restore_slices && let Some(slice) = snapshot.get("slice") {
            fields.insert("slice".into(), slice.clone());
        }
        if let Err(error) = self.load_source(ctx, root) {
            self.error = error;
        }
        self.set_default_edges();
    }

    fn switch_to_separate(&mut self, root: &std::path::Path) -> Result<(), String> {
        if let Some(saved) = &self.saved_separate
            && saved["slice_mode"] == self.value["slice_mode"]
        {
            let pieces = saved["slice_sources"].clone();
            self.install_separate(pieces);
            return Ok(());
        }
        let binding = scene_logic::document::WindowBinding::parse(
            &self.value,
            PathUse::Runtime,
            scene::LIMITS,
        )
        .map_err(|e| format!("{e:?}"))?;
        let (pixels, _) = scene::image(root, binding.image_parts()[0])?;
        let texture = TextureSize::new(pixels.size[0], pixels.size[1])
            .ok_or("ウィンドウ画像のサイズが不正です。")?;
        let geometry = binding
            .geometry(texture, scene::LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let [near, center, far] = geometry.patches.as_slice() else {
            return Err("3スライスの設定が不正です。".into());
        };
        let part = |patch: &scene_logic::window::Patch| {
            let [u0, v0, u1, v1] = patch.uv.edges();
            json!({"file":self.value["file"],"uv":{"u0":u0,"v0":v0,"u1":u1,"v1":v1}})
        };
        let keys = self.part_keys();
        let pieces = json!({(keys[0]):part(near),"center":part(center),(keys[2]):part(far)});
        self.install_separate(pieces);
        Ok(())
    }

    fn install_separate(&mut self, pieces: Value) {
        self.saved_single = Some(self.value.clone());
        let fields = self.value.as_object_mut().unwrap();
        for key in ["file", "uv", "slice"] {
            fields.shift_remove(key);
        }
        self.value["slice_source_mode"] = json!("separate");
        self.value["slice_sources"] = pieces;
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
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let size = fit(self.extent.map(|n| n as usize), [360.0, 260.0]);
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        painter.image(source.id(), response.rect, self.uv, egui::Color32::WHITE);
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
        let mut draft = Draft::open(&ctx, &root, &reference, &value);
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
        draft.switch_to_separate(&root).unwrap();
        draft.value["slice_sources"]["left"] = json!({"file":"./assets/ui/left.png"});
        draft.value["slice_sources"]["right"] = json!({"file":"./assets/ui/right.png"});
        let image = scene::resolve_visual(&root, Kind::Window, &draft.value, 0)
            .unwrap()
            .unwrap();
        assert_eq!(&image.pixels.rgba[..4], &colors[0]);
        assert_eq!(&image.pixels.rgba[4..8], &colors[0]);
        assert_eq!(&image.pixels.rgba[8..12], &[255; 4]);
        assert_eq!(&image.pixels.rgba[72..76], &colors[1]);
        assert_eq!(&image.pixels.rgba[76..80], &colors[1]);
        draft.switch_to_single(&ctx, &root);
        assert_eq!(draft.value["file"], "./assets/ui/test.png");
        assert!(draft.value.get("slice_sources").is_none());
        draft.switch_to_separate(&root).unwrap();
        assert_eq!(
            draft.value["slice_sources"]["left"]["file"],
            "./assets/ui/left.png"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
