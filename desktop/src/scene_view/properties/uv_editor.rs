use crate::scene_view::{Value, egui, scene};
#[path = "../../../../rust/preview/authoring/editor_uv.rs"]
mod editor_uv;
use editor_uv::{DRAW, HANDLE_TOLERANCE, MOVE, UvDrag, edited_rect, handle_points, nudge_rect};
use scene_logic::{
    asset::PathUse,
    document::image_source,
    uv::{PixelRect, TextureSize, UvRect},
};

#[derive(Default)]
pub(in crate::scene_view) struct UvEditor {
    draft: Option<Draft>,
    open_requested: Option<String>,
    inline_error: Option<(String, Value, String)>,
}

struct Draft {
    path: String,
    original: Value,
    texture: egui::TextureHandle,
    size: TextureSize,
    edges: [f64; 4],
    pixels: [i64; 4],
    normalized: [f64; 4],
    move_step: i32,
    drag: Option<UvDrag>,
    pixel_error: bool,
    zoom: f32,
    force_draw: bool,
    dirty: bool,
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
    if let Some(items) = value.as_array() {
        for (index, child) in items.iter().enumerate() {
            sources(child, &format!("{prefix}/{index}"), output);
        }
    }
}

pub(in crate::scene_view) fn slot_label(path: &str) -> String {
    match path {
        "/slice_sources/left" => return "左端".into(),
        "/slice_sources/center" => return "中央".into(),
        "/slice_sources/right" => return "右端".into(),
        "/slice_sources/top" => return "上端".into(),
        "/slice_sources/bottom" => return "下端".into(),
        _ => {}
    }
    if path.is_empty() {
        return "画像".into();
    }
    let mut parts = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != "state");
    let state = match parts.next() {
        Some("idle") => "押下前",
        Some("on push") => "押下中",
        Some("off") => "OFF",
        Some("on") => "ON",
        _ => return path.to_owned(),
    };
    match parts.next() {
        Some("repeat") => format!("{state}・中央／反復"),
        Some("edge_layout") => format!("{state}・右端"),
        _ => state.to_owned(),
    }
}

impl UvEditor {
    pub(in crate::scene_view) fn request_first(&mut self, record: &Value, optional_uv: bool) {
        self.open_requested = Self::paths(record, optional_uv).into_iter().next();
    }
    pub(in crate::scene_view) fn request_menu(
        &mut self,
        ui: &mut egui::Ui,
        record: &Value,
        optional_uv: bool,
    ) {
        for path in Self::paths(record, optional_uv) {
            let label = slot_label(&path);
            if ui.button(label).clicked() {
                self.open_requested = Some(path);
                ui.close_menu();
            }
        }
    }

    fn paths(record: &Value, optional_uv: bool) -> Vec<String> {
        let mut paths = Vec::new();
        sources(record, "", &mut paths);
        if let Some(parts) = record["slice_sources"].as_object() {
            paths.extend(
                parts
                    .iter()
                    .filter(|(_, part)| part.get("file").is_some() && part.get("uv").is_none())
                    .map(|(key, _)| format!("/slice_sources/{key}")),
            );
        }
        if optional_uv && record.get("file").is_some() && record.get("uv").is_none() {
            paths.insert(0, String::new());
        }
        paths
    }

    pub(in crate::scene_view) fn active(&self) -> bool {
        self.draft.is_some()
    }

    pub(in crate::scene_view) fn show(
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
                format!("UV編集 {}", slot_label(&path))
            };
            if (ui.button(label).clicked() || requested.as_ref() == Some(&path))
                && let Some(source) = record.pointer(&path)
            {
                let result = Draft::load(ui, root, path, source);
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
            let screen = ui.ctx().screen_rect();
            let width = (screen.width() - 48.0).clamp(1.0, 1050.0);
            ui.set_width(width);
            ui.heading("素材 UV 編集");
            ui.label(draft.original["file"].as_str().unwrap_or_default());
            egui::ScrollArea::vertical()
                .id_salt("standalone-uv-body")
                .max_height((screen.height() - 130.0).max(1.0))
                .auto_shrink([false, true])
                .show(ui, |ui| draft.workspace(ui, false));
            let valid = draft.valid();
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

    pub(in crate::scene_view) fn show_inline(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        path: &str,
        source: &mut Value,
        advanced: bool,
    ) -> bool {
        if source.get("file").is_none() {
            self.draft = None;
            self.inline_error = None;
            return true;
        }
        if self
            .inline_error
            .as_ref()
            .is_some_and(|(slot, original, _)| slot == path && original == source)
        {
            let error = &self.inline_error.as_ref().unwrap().2;
            ui.colored_label(egui::Color32::LIGHT_RED, error);
            if !ui.button("画像を再読込").clicked() {
                return false;
            }
            self.inline_error = None;
        }
        if self
            .draft
            .as_ref()
            .is_none_or(|draft| draft.path != path || draft.original != *source)
        {
            match Draft::load(ui, root, path.to_owned(), source) {
                Ok(draft) => {
                    self.draft = Some(draft);
                    self.inline_error = None;
                }
                Err(error) => {
                    self.inline_error = Some((path.to_owned(), source.clone(), error));
                    self.draft = None;
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        &self.inline_error.as_ref().unwrap().2,
                    );
                    return false;
                }
            }
        }
        let draft = self.draft.as_mut().unwrap();
        ui.push_id(path, |ui| draft.workspace(ui, advanced));
        if draft.valid() && draft.drag.is_none() && draft.dirty {
            let [u0, v0, u1, v1] = draft.edges;
            let uv = serde_json::json!({"u0":u0,"v0":v0,"u1":u1,"v1":v1});
            if source["uv"] != uv {
                source["uv"] = uv;
                draft.original = source.clone();
            }
            draft.dirty = false;
        }
        draft.valid()
    }
}

impl Draft {
    fn load(
        ui: &egui::Ui,
        root: &std::path::Path,
        path: String,
        source: &Value,
    ) -> Result<Self, String> {
        let mut full_source = source.clone();
        full_source
            .as_object_mut()
            .ok_or("素材設定が不正です。")?
            .shift_remove("uv");
        let (pixels, _) = scene::image(
            root,
            image_source(&full_source, PathUse::Runtime, false)
                .map_err(|error| format!("{error:?}"))?,
        )?;
        let size =
            TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("画像サイズが不正です。")?;
        let original_rect = image_source(source, PathUse::Runtime, false)
            .ok()
            .and_then(|source| match source {
                scene_logic::asset::ImageSource::File { uv, .. } => {
                    uv.unwrap_or(UvRect::FULL).pixels(size)
                }
                _ => None,
            });
        // An invalid authored UV may be repaired using the original image. Keep
        // the draft invalid until the user explicitly defines a replacement.
        let rect = original_rect
            .or_else(|| UvRect::FULL.pixels(size))
            .ok_or("切り出し範囲が不正です。")?;
        let edges = rect
            .authored_uv(size)
            .ok_or("切り出し範囲が不正です。")?
            .edges();
        let texture = ui.ctx().load_texture(
            "UV source",
            egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
            egui::TextureOptions::NEAREST,
        );
        let [x, y] = rect.origin();
        let [w, h] = rect.size();
        Ok(Self {
            path,
            original: source.clone(),
            texture,
            size,
            edges,
            pixels: [x, y, w, h].map(i64::from),
            normalized: edges,
            move_step: 1,
            drag: None,
            pixel_error: original_rect.is_none(),
            zoom: 1.0,
            force_draw: false,
            dirty: false,
        })
    }

    fn valid(&self) -> bool {
        !self.pixel_error
            && UvRect::new(self.edges)
                .and_then(|uv| uv.pixels(self.size))
                .is_some()
    }

    fn set_rect(&mut self, rect: PixelRect) {
        if let Some(uv) = rect.authored_uv(self.size) {
            let [x, y] = rect.origin();
            let [w, h] = rect.size();
            self.edges = uv.edges();
            self.pixels = [x, y, w, h].map(i64::from);
            self.normalized = self.edges;
            self.pixel_error = false;
            self.dirty = true;
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, advanced: bool) {
        let width = ui.available_width();
        let height = (ui.ctx().screen_rect().height() * 0.43).clamp(160.0, 420.0);
        if width < 620.0 {
            self.image_area(ui, width, height.min(280.0));
            self.settings(ui, advanced);
        } else {
            ui.columns(2, |columns| {
                let left = columns[0].available_width();
                self.image_area(&mut columns[0], left, height);
                self.settings(&mut columns[1], advanced);
            });
        }
    }

    fn image_area(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        ui.label("枠の中：移動 ／ 角・辺：サイズ変更 ／ 枠の外：範囲を作成");
        egui::ScrollArea::both()
            .id_salt("uv-image-scroll")
            .max_width(width)
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.preview(ui, egui::vec2(width - 16.0, height - 16.0))
            });
        ui.horizontal_wrapped(|ui| {
            let [w, h] = self.size.extent();
            ui.label(format!("元画像 {w} × {h} px"));
            if ui.button("−").clicked() {
                self.zoom = (self.zoom / 1.5).max(1.0);
            }
            if ui.button("全体表示").clicked() {
                self.zoom = 1.0;
            }
            if ui.button("＋").clicked() {
                self.zoom = (self.zoom * 1.5).min(8.0);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
        });
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.force_draw, "範囲を描き直す");
            if ui.button("全範囲").clicked()
                && let Some(rect) = UvRect::FULL.pixels(self.size)
            {
                self.set_rect(rect);
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, advanced: bool) {
        ui.strong("ピクセル範囲（整数）");
        ui.label("数値・項目名のホイールで1pxずつ調整");
        self.fields(ui);
        self.move_controls(ui);
        if advanced {
            ui.collapsing("正規化UVで指定（詳細設定）", |ui| {
                self.uv_fields(ui)
            });
        } else {
            ui.strong("正規化UV（0〜1）");
            self.uv_fields(ui);
        }
        if self.pixel_error {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                "有効な切り出し範囲を指定してください。",
            );
        }
        ui.strong("選択範囲のプレビュー");
        self.crop_preview(ui);
    }

    fn move_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("移動量 (px)");
            crate::widgets::numeric_input::drag(ui, &mut self.move_step, |field| {
                field.range(1..=i32::MAX)
            });
            for (label, direction) in [
                ("左", [-1, 0]),
                ("上", [0, -1]),
                ("下", [0, 1]),
                ("右", [1, 0]),
            ] {
                if ui
                    .add_enabled(self.valid(), egui::Button::new(label))
                    .clicked()
                    && let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
                {
                    let start = rect.origin();
                    // Translate the origin by direction × step. The MOVE handler clamps the crop to the image.
                    let x = start[0].saturating_add_signed(direction[0] * self.move_step);
                    let y = start[1].saturating_add_signed(direction[1] * self.move_step);
                    if let Some(next) = edited_rect(
                        UvDrag {
                            texture: self.size,
                            rect,
                            start,
                            mode: MOVE,
                        },
                        x,
                        y,
                    ) {
                        self.set_rect(next);
                    }
                }
            }
            if ui
                .add_enabled(self.valid(), egui::Button::new("UV情報をコピー"))
                .clicked()
            {
                let [u0, v0, u1, v1] = self.edges;
                ui.ctx()
                    .copy_text(serde_json::json!({"u0":u0,"v0":v0,"u1":u1,"v1":v1}).to_string());
            }
        });
    }
    fn fields(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut wheel = None;
        egui::Grid::new("uv-pixel-fields")
            .num_columns(4)
            .show(ui, |ui| {
                for (index, label) in ["X", "Y", "幅", "高さ"].into_iter().enumerate() {
                    let name = ui.label(label);
                    let field =
                        crate::widgets::numeric_input::drag(ui, &mut self.pixels[index], |field| {
                            field.speed(1)
                        });
                    changed |= field.changed();
                    if let Some(direction) = wheel_direction(ui, name.hovered() || field.hovered())
                    {
                        wheel = Some((index, direction));
                    }
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        if ui.button("ピクセル値を反映").clicked() || changed {
            let rect = self.pixels.map(u32::try_from);
            let [Ok(x), Ok(y), Ok(w), Ok(h)] = rect else {
                self.pixel_error = true;
                return;
            };
            match PixelRect::new([x, y], [w, h], self.size) {
                Some(rect) => self.set_rect(rect),
                None => self.pixel_error = true,
            }
        }
        if let Some((field, direction)) = wheel {
            self.nudge(field, direction);
        }
    }

    fn uv_fields(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut wheel = None;
        let size = self.size.extent();
        egui::Grid::new("uv-normalized-fields")
            .num_columns(2)
            .show(ui, |ui| {
                for (index, label) in ["U開始", "V開始", "U終了", "V終了"].into_iter().enumerate()
                {
                    let name = ui.label(label);
                    let field = crate::widgets::numeric_input::drag(
                        ui,
                        &mut self.normalized[index],
                        |field| field.speed(1.0 / size[index % 2]).max_decimals(10),
                    );
                    changed |= field.changed();
                    if let Some(direction) = wheel_direction(ui, name.hovered() || field.hovered())
                    {
                        wheel = Some((index + 4, direction));
                    }
                    ui.end_row();
                }
            });
        if ui.button("UV値を反映").clicked() || changed {
            match UvRect::new(self.normalized).and_then(|uv| uv.pixels(self.size)) {
                Some(rect) => self.set_rect(rect),
                None => self.pixel_error = true,
            }
        }
        if let Some((field, direction)) = wheel {
            self.nudge(field, direction);
        }
    }

    fn nudge(&mut self, field: usize, direction: i32) {
        if self.valid()
            && let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            && let Some(rect) = nudge_rect(self.size, rect, field, direction)
        {
            self.set_rect(rect);
        }
    }

    fn preview(&mut self, ui: &mut egui::Ui, available: egui::Vec2) {
        let [w, h] = self.size.extent();
        let size = egui::vec2(w as f32, h as f32);
        // Fit the whole image to the viewport before applying the user-selected magnification.
        let fit = (available.x.max(1.0) / size.x).min(available.y.max(1.0) / size.y);
        let display = size * fit * self.zoom;
        let (canvas, _) = ui.allocate_exact_size(
            (display + egui::vec2(16.0, 16.0)).max(available),
            egui::Sense::hover(),
        );
        let rect = egui::Rect::from_center_size(canvas.center(), display);
        let response = ui.interact(
            rect,
            ui.id().with("uv-selection"),
            egui::Sense::click_and_drag(),
        );
        let painter = ui.painter_at(canvas);
        painter.rect_filled(canvas, 0.0, ui.visuals().extreme_bg_color);
        if self.drag.is_none()
            && response.hovered()
            && ui.input(|i| i.modifiers.command || i.modifiers.alt)
        {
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
        if let Some(pixel) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            && let Some(uv) = pixel.normalized(self.size)
        {
            let [u0, v0, u1, v1] = uv.edges();
            let rect = egui::Rect::from_min_max(
                response.rect.min + response.rect.size() * egui::vec2(u0 as f32, v0 as f32),
                response.rect.min + response.rect.size() * egui::vec2(u1 as f32, v1 as f32),
            );
            let image = response.rect;
            let shade = egui::Color32::from_black_alpha(133);
            for outside in [
                egui::Rect::from_min_max(image.min, egui::pos2(image.right(), rect.top())),
                egui::Rect::from_min_max(egui::pos2(image.left(), rect.bottom()), image.max),
                egui::Rect::from_min_max(
                    egui::pos2(image.left(), rect.top()),
                    egui::pos2(rect.left(), rect.bottom()),
                ),
                egui::Rect::from_min_max(
                    egui::pos2(rect.right(), rect.top()),
                    egui::pos2(image.right(), rect.bottom()),
                ),
            ] {
                painter.rect_filled(outside, 0.0, shade);
            }
            let color = egui::Color32::from_rgb(255, 197, 109);
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.5, color),
                egui::StrokeKind::Inside,
            );
            {
                for point in handle_points(pixel) {
                    let center = response.rect.min
                        + response.rect.size()
                            * egui::vec2((point[0] / w) as f32, (point[1] / h) as f32);
                    let handle = egui::Rect::from_center_size(center, egui::vec2(8.0, 8.0));
                    painter.rect_filled(handle, 0.0, color);
                    painter.rect_stroke(
                        handle,
                        0.0,
                        egui::Stroke::new(1.0, egui::Color32::DARK_GRAY),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    }

    fn crop_preview(&self, ui: &mut egui::Ui) {
        if let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            && let Some(uv) = rect.normalized(self.size)
        {
            let [u0, v0, u1, v1] = uv.edges();
            let [w, h] = rect.size();
            let cropped = egui::vec2(w as f32, h as f32);
            let scale = (ui.available_width().min(300.0) / cropped.x)
                .min(140.0 / cropped.y)
                .min(6.0);
            ui.label(format!("切り出し範囲 {w} × {h} px",));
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
                (f64::from(unit.x.clamp(0.0, 1.0)) * w).round_ties_even() as u32,
                (f64::from(unit.y.clamp(0.0, 1.0)) * h).round_ties_even() as u32,
            ]
        };
        if let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| response.ctx.input(|input| input.pointer.interact_pos()))
        {
            if response.hovered()
                && let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            {
                let mode = self.drag.map_or_else(
                    || self.pick_mode(response.rect, rect, pointer, pixel_at(pointer)),
                    |drag| drag.mode,
                );
                response.ctx.set_cursor_icon(match mode {
                    0 | 4 => egui::CursorIcon::ResizeNwSe,
                    2 | 6 => egui::CursorIcon::ResizeNeSw,
                    1 | 5 => egui::CursorIcon::ResizeVertical,
                    3 | 7 => egui::CursorIcon::ResizeHorizontal,
                    MOVE => egui::CursorIcon::Move,
                    _ => egui::CursorIcon::Crosshair,
                });
            }
            if (response.drag_started_by(egui::PointerButton::Primary)
                || response.clicked_by(egui::PointerButton::Primary))
                && let Some(rect) = UvRect::new(self.edges).and_then(|uv| uv.pixels(self.size))
            {
                let point = response
                    .ctx
                    .input(|input| input.pointer.press_origin())
                    .unwrap_or(pointer);
                let start = pixel_at(point);
                let mode = self.pick_mode(response.rect, rect, point, start);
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
                    || response.drag_stopped_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary) && drag.mode == DRAW)
            {
                let [x, y] = pixel_at(pointer);
                if let Some(rect) = edited_rect(drag, x, y) {
                    self.set_rect(rect);
                }
            }
        }
        if !response.ctx.input(|input| input.pointer.primary_down()) {
            self.drag = None;
        }
    }

    fn pick_mode(
        &self,
        display: egui::Rect,
        rect: PixelRect,
        point: egui::Pos2,
        pixel: [u32; 2],
    ) -> usize {
        if self.force_draw {
            return DRAW;
        }
        let [w, h] = self.size.extent();
        handle_points(rect)
            .iter()
            .enumerate()
            .filter_map(|(index, handle)| {
                let screen = display.min
                    + display.size() * egui::vec2((handle[0] / w) as f32, (handle[1] / h) as f32);
                let difference = point - screen;
                (f64::from(difference.x.abs()) <= HANDLE_TOLERANCE
                    && f64::from(difference.y.abs()) <= HANDLE_TOLERANCE)
                    .then_some((index, difference.length_sq()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
            .unwrap_or_else(|| {
                let [x, y] = rect.origin();
                let [w, h] = rect.size();
                if (x..=x + w).contains(&pixel[0]) && (y..=y + h).contains(&pixel[1]) {
                    MOVE
                } else {
                    DRAW
                }
            })
    }
}

fn wheel_direction(ui: &egui::Ui, hovered: bool) -> Option<i32> {
    if !hovered {
        return None;
    }
    let delta = ui.input_mut(|input| {
        let delta = input.raw_scroll_delta.y;
        input.smooth_scroll_delta.y = 0.0;
        delta
    });
    if delta > 0.0 {
        Some(1)
    } else if delta < 0.0 {
        Some(-1)
    } else {
        None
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
