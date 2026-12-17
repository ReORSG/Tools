use eframe::egui;
use scene_logic::asset::{AssetPath, ImageSource, PathUse};
use std::path::{Path, PathBuf};
use tools_desktop::{plist, scene};
use tools_platform::{invoke, path, read, write};

#[derive(Default)]
pub struct AtlasView {
    root: PathBuf,
    file: String,
    frames: Vec<String>,
    filter: String,
    selected: String,
    pixels: Option<scene::Pixels>,
    texture: Option<egui::TextureHandle>,
}
impl AtlasView {
    pub fn open(&mut self, root: &Path, file: &str) -> Result<(), String> {
        let source = format!("./{file}");
        AssetPath::new(&source, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
        let bytes = read::read_at(root, file, read::MAX_READ).map_err(|e| e.to_string())?;
        self.frames = scene_logic::atlas::plist_frame_geometry(plist::parse(&bytes)?.as_ref())
            .map_err(|e| format!("{e:?}"))?
            .into_keys()
            .collect();
        self.root = root.into();
        self.file = file.into();
        self.selected.clear();
        self.texture = None;
        self.pixels = None;
        Ok(())
    }
    pub fn show(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.root != root || self.file.is_empty() {
            ui.label("Select a plist file");
            return;
        }
        ui.heading(&self.file);
        ui.text_edit_singleline(&mut self.filter);
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for frame in self.frames.iter().filter(|frame| {
                    frame
                        .to_ascii_lowercase()
                        .contains(&self.filter.to_ascii_lowercase())
                }) {
                    if ui
                        .selectable_label(self.selected == *frame, frame)
                        .clicked()
                    {
                        chosen = Some(frame.clone());
                    }
                }
            });
        if let Some(frame) = chosen {
            let source = format!("./{}", self.file);
            let result = AssetPath::new(&source, PathUse::Authoring)
                .map_err(|e| format!("{e:?}"))
                .and_then(|path| {
                    scene::image(
                        root,
                        ImageSource::PlistSprite {
                            path,
                            sprite: &frame,
                            texture: None,
                        },
                    )
                });
            match result {
                Ok((pixels, _)) => {
                    self.texture = Some(ui.ctx().load_texture(
                        &frame,
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|n| n as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions::LINEAR,
                    ));
                    self.selected = frame;
                    self.pixels = Some(pixels);
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
        if let (Some(texture), Some(pixels)) = (&self.texture, &self.pixels) {
            ui.label(format!("{} x {}", pixels.size[0], pixels.size[1]));
            ui.add(egui::Image::new(texture).max_size(egui::vec2(ui.available_width(), 350.0)));
            if ui.button("Export PNG").clicked() {
                *status = export(root, &self.selected, pixels).unwrap_or_else(|error| error);
            }
        }
    }
}
fn export(root: &Path, label: &str, pixels: &scene::Pixels) -> Result<String, String> {
    let (_, bytes) = invoke(
        &serde_json::json!({"root":root,"operation":"image_encode","dimensions":pixels.size}),
        pixels.rgba.as_slice(),
    )
    .map_err(|e| e.to_string())?;
    let name: String = label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(90)
        .collect();
    let name = name.trim_matches(['.', '_']);
    let name = if name.is_empty() { "export" } else { name };
    for index in 1..10000 {
        let suffix = if index == 1 {
            String::new()
        } else {
            format!("_{index}")
        };
        let file = format!("out/viewer/{name}{suffix}.png");
        if path::resolve(root, &file, false)
            .map_err(|e| e.to_string())?
            .exists()
        {
            continue;
        }
        let stamp = tools_desktop::backup_stamp()?;
        write::atomic_write(
            root,
            &file,
            &bytes,
            write::WritePolicy::Authored {
                expected: None,
                overwrite: false,
                stamp: &stamp,
            },
        )
        .map_err(|e| e.to_string())?;
        return Ok(file);
    }
    Err("No free export filename".into())
}
