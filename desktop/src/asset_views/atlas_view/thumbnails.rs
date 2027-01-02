use eframe::egui;
use std::collections::HashMap;
use tools_desktop::scene::Pixels;

#[derive(Default)]
pub(super) struct Grid {
    pub enabled: bool,
    textures: HashMap<usize, Result<egui::TextureHandle, String>>,
}

impl Grid {
    pub fn clear(&mut self) {
        self.textures.clear();
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        items: &[usize],
        frames: &[String],
        selected: &str,
        reset: bool,
        load: impl Fn(&str) -> Result<Pixels, String>,
    ) -> Option<String> {
        if items.is_empty() {
            self.clear();
            ui.weak("該当する項目がありません。");
            return None;
        }
        // Columns = available width divided by the tile width including its gutter.
        let columns = ((ui.available_width() - 16.0) / (72.0 + ui.spacing().item_spacing.x))
            .floor()
            .max(1.0) as usize;
        let mut chosen = None;
        let mut scroll = egui::ScrollArea::vertical().id_salt("sprite-thumbnails");
        if reset {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, 72.0, items.len().div_ceil(columns), |ui, range| {
            let visible = &items[range.start * columns..(range.end * columns).min(items.len())];
            self.textures
                .retain(|key, _| visible.binary_search(key).is_ok());
            let mut budget = 2;
            for row in visible.chunks(columns) {
                ui.horizontal(|ui| {
                    for item in row {
                        let name = frames[*item].as_str();
                        if !self.textures.contains_key(item) && budget > 0 {
                            budget -= 1;
                            let image = load(name).map(|pixels| thumbnail(ui.ctx(), &pixels));
                            self.textures.insert(*item, image);
                        }
                        let (rect, response) =
                            ui.allocate_exact_size(egui::Vec2::splat(72.0), egui::Sense::click());
                        let fill = if name == selected {
                            ui.visuals().selection.bg_fill
                        } else if response.hovered() {
                            ui.visuals().widgets.hovered.bg_fill
                        } else {
                            ui.visuals().extreme_bg_color
                        };
                        ui.painter().rect_filled(rect, 3.0, fill);
                        let mut tooltip = name.to_owned();
                        match self.textures.get(item) {
                            Some(Ok(texture)) => {
                                let target = egui::Rect::from_center_size(
                                    rect.center(),
                                    texture.size_vec2(),
                                );
                                ui.painter().image(
                                    texture.id(),
                                    target,
                                    egui::Rect::from_min_max(
                                        egui::Pos2::ZERO,
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            }
                            Some(Err(error)) => {
                                tooltip.push_str(&format!("\n{error}"));
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "!",
                                    egui::FontId::proportional(18.0),
                                    ui.visuals().error_fg_color,
                                );
                            }
                            None => ui.ctx().request_repaint(),
                        }
                        if response.on_hover_text(tooltip).clicked() {
                            chosen = Some(name.to_owned());
                        }
                    }
                });
            }
        });
        chosen
    }
}

fn thumbnail(ctx: &egui::Context, pixels: &Pixels) -> egui::TextureHandle {
    let [width, height] = pixels.size.map(|n| n as usize);
    // Fit the longer side to 64 pixels, then sample the center of each output cell.
    let longest = width.max(height).max(1);
    let size = [width, height].map(|n| (n * 64 / longest).max(1));
    let mut rgba = Vec::with_capacity(size[0] * size[1] * 4);
    for y in 0..size[1] {
        let sy = (2 * y + 1) * height / (2 * size[1]);
        for x in 0..size[0] {
            let sx = (2 * x + 1) * width / (2 * size[0]);
            let start = (sy * width + sx) * 4;
            rgba.extend_from_slice(&pixels.rgba[start..start + 4]);
        }
    }
    ctx.load_texture(
        "sprite-thumbnail",
        egui::ColorImage::from_rgba_unmultiplied(size, &rgba),
        egui::TextureOptions::LINEAR,
    )
}
