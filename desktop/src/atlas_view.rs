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
    motions: Vec<(String, String)>,
    animation: crate::other_views::MotionPreview,
    selected_motion: usize,
}
impl AtlasView {
    pub fn open(&mut self, root: &Path, file: &str) -> Result<(), String> {
        let source = format!("./{file}");
        AssetPath::new(&source, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
        let bytes = read::read_at(root, file, read::MAX_READ).map_err(|e| e.to_string())?;
        self.motions.clear();
        self.frames.clear();
        self.selected_motion = 0;
        self.animation = Default::default();
        if file.to_ascii_lowercase().ends_with(".exportjson") {
            let document = tools_desktop::parse_export(&bytes, read::MAX_READ)?;
            if document.kind() == scene_logic::export::Kind::Widget {
                for key in document
                    .widget_actions()
                    .map_err(|e| format!("{e:?}"))?
                    .keys()
                {
                    self.motions.push((String::new(), (*key).to_owned()));
                }
            } else {
                for animation in document.raw()["animation_data"]
                    .as_array()
                    .ok_or("Missing animations")?
                {
                    let owner = animation["name"].as_str().ok_or("Missing armature name")?;
                    for movement in animation["mov_data"]
                        .as_array()
                        .ok_or("Missing movements")?
                    {
                        self.motions.push((
                            owner.into(),
                            movement["name"]
                                .as_str()
                                .ok_or("Missing movement name")?
                                .into(),
                        ));
                    }
                }
            }
        } else {
            self.frames = scene_logic::atlas::plist_frame_geometry(plist::parse(&bytes)?.as_ref())
                .map_err(|e| format!("{e:?}"))?
                .into_keys()
                .collect();
        }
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
        if self.file.to_ascii_lowercase().ends_with(".exportjson") {
            self.show_motion(ui, root, status);
            return;
        }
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
impl AtlasView {
    fn show_motion(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.motions.is_empty() {
            ui.label("No motions");
            return;
        }
        egui::ComboBox::from_id_salt("viewer-motion")
            .selected_text(&self.motions[self.selected_motion].1)
            .show_ui(ui, |ui| {
                for (index, (owner, key)) in self.motions.iter().enumerate() {
                    ui.selectable_value(&mut self.selected_motion, index, format!("{owner} {key}"));
                }
            });
        let (owner, key) = &self.motions[self.selected_motion];
        let source = serde_json::json!({"file":format!("./{}",self.file),"key":key,"armature_name":if owner.is_empty(){None}else{Some(owner)}});
        if let Err(error) = self.animation.show_asset(ui, root, source) {
            *status = error;
            return;
        }
        if ui.button("Export frame PNG").clicked()
            && let Some(pixels) = &self.animation.pixels
        {
            *status = export(root, key, pixels).unwrap_or_else(|e| e);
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
