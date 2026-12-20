use eframe::egui;
use std::path::PathBuf;

pub(super) fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let color = egui::Color32::from_rgb;
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = color(18, 24, 36);
    style.visuals.window_fill = color(27, 41, 61);
    style.visuals.extreme_bg_color = color(16, 23, 34);
    style.visuals.faint_bg_color = color(29, 41, 60);
    style.visuals.widgets.inactive.bg_fill = color(35, 48, 68);
    style.visuals.widgets.inactive.weak_bg_fill = color(35, 48, 68);
    style.visuals.widgets.hovered.bg_fill = color(39, 57, 77);
    style.visuals.widgets.hovered.weak_bg_fill = color(39, 57, 77);
    style.visuals.widgets.active.bg_fill = color(41, 73, 106);
    style.visuals.selection.bg_fill = color(37, 76, 114);
    style.visuals.selection.stroke.color = color(120, 192, 255);
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    ctx.set_style(style);
}

pub(super) fn configure_fonts(ctx: &egui::Context) {
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("WINDIR") {
        let path = PathBuf::from(windows).join("Fonts").join("meiryo.ttc");
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            let name = "system-japanese".to_owned();
            fonts
                .font_data
                .insert(name.clone(), egui::FontData::from_owned(bytes).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
            ctx.set_fonts(fonts);
        }
    }
    #[cfg(not(windows))]
    let _ = ctx;
}
