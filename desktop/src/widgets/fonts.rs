use eframe::egui;
use std::sync::{Arc, OnceLock};

pub(crate) fn definitions() -> &'static egui::FontDefinitions {
    static FONTS: OnceLock<egui::FontDefinitions> = OnceLock::new();
    FONTS.get_or_init(|| {
        let fonts = egui::FontDefinitions::default();
        #[cfg(windows)]
        let fonts = {
            let mut fonts = fonts;
            if let Some(windows) = std::env::var_os("WINDIR") {
                let path = std::path::PathBuf::from(windows)
                    .join("Fonts")
                    .join("meiryo.ttc");
                if let Ok(bytes) = std::fs::read(path) {
                    let name = "system-japanese".to_owned();
                    fonts
                        .font_data
                        .insert(name.clone(), egui::FontData::from_owned(bytes).into());
                    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                        fonts.families.entry(family).or_default().push(name.clone());
                    }
                }
            }
            fonts
        };
        fonts
    })
}

pub(crate) fn preview_font() -> Option<&'static Arc<egui::FontData>> {
    let fonts = definitions();
    fonts.font_data.get("system-japanese").or_else(|| {
        fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .and_then(|names| names.iter().find_map(|name| fonts.font_data.get(name)))
    })
}
