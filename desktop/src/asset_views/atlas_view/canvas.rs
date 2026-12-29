use eframe::egui::{self, Color32, Rect, Vec2};
use tools_desktop::scene::Pixels;

#[derive(Default)]
pub(super) struct Canvas {
    scale: Option<f32>,
    pan: Vec2,
    background: usize,
}

impl Canvas {
    pub(super) fn reset(&mut self) {
        self.scale = None;
        self.pan = Vec2::ZERO;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        texture: &egui::TextureHandle,
        pixels: &Pixels,
    ) {
        let [width, height] = pixels.size;
        let density = ui.ctx().pixels_per_point();
        let mut factor = 1.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{width} × {height} px"));
            if ui.selectable_label(self.scale.is_none(), "全体").clicked() {
                self.reset();
            }
            if ui.button("原寸").clicked() {
                self.scale = Some(1.0);
                self.pan = Vec2::ZERO;
            }
            if ui.button("−").clicked() {
                factor = 0.5;
            }
            if ui.button("＋").clicked() {
                factor = 2.0;
            }
            for (index, label) in ["市松", "白", "黒"].iter().enumerate() {
                ui.selectable_value(&mut self.background, index, *label);
            }
        });
        let available = ui.available_size().max(Vec2::splat(1.0));
        let (response, painter) = ui.allocate_painter(available, egui::Sense::click_and_drag());
        let viewport = response.rect;
        if response.double_clicked() {
            self.reset();
        }
        // Logical dimensions at 100% = source pixels / physical pixels per point.
        let native = texture.size_vec2() / density;
        let fit = (available.x / native.x)
            .min(available.y / native.y)
            .min(1.0);
        let old = self.scale.unwrap_or(fit);
        let pointer = response.hover_pos();
        if pointer.is_some() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            // Each 120 points of wheel travel doubles the magnification.
            factor *= (wheel / 120.0).exp2();
        }
        if factor != 1.0 {
            let scale = (old * factor).clamp(fit.min(0.05), 64.0);
            let anchor = pointer.unwrap_or(viewport.center()) - viewport.center();
            // Keep the source pixel below the cursor fixed as the scale changes.
            self.pan = anchor - (anchor - self.pan) * (scale / old);
            self.scale = Some(scale);
        }
        let scale = self.scale.unwrap_or(fit);
        let size = native * scale;
        let limit = ((size - available) * 0.5).max(Vec2::ZERO);
        self.pan = (self.pan + response.drag_delta()).clamp(-limit, limit);
        let image = Rect::from_center_size(viewport.center() + self.pan, size);
        let visible = image.intersect(viewport);
        painter.rect_filled(
            visible,
            0.0,
            match self.background {
                1 => Color32::WHITE,
                2 => Color32::BLACK,
                _ => Color32::from_gray(120),
            },
        );
        if self.background == 0 {
            let tile = 16.0;
            for y in 0..(visible.height() / tile).ceil() as usize {
                for x in (y % 2..(visible.width() / tile).ceil() as usize).step_by(2) {
                    let origin = visible.min + egui::vec2(x as f32, y as f32) * tile;
                    painter.rect_filled(
                        Rect::from_min_size(origin, Vec2::splat(tile)).intersect(visible),
                        0.0,
                        Color32::from_gray(155),
                    );
                }
            }
        }
        painter.image(
            texture.id(),
            image,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        if let Some(pos) = pointer.filter(|p| image.contains(*p)) {
            // Source coordinate = relative pointer position × source dimensions.
            let point = (pos - image.min) / scale * density;
            let (x, y) = (point.x as usize, point.y as usize);
            if x < width as usize && y < height as usize {
                let offset = (y * width as usize + x) * 4;
                if let Some([r, g, b, a]) = pixels.rgba.get(offset..offset + 4) {
                    response.on_hover_text(format!("{:.1}%   X {x}  Y {y}\nRGBA  {r}, {g}, {b}, {a}\nホイールで拡大縮小・ドラッグで移動・ダブルクリックで全体表示",scale*100.0));
                }
            }
        }
    }
}
