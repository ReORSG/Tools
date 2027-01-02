mod browser;
mod canvas;
mod thumbnails;
use eframe::egui;
use scene_logic::asset::{AssetPath, ImageSource, PathUse};
use std::path::{Path, PathBuf};
use tools_desktop::{plist, scene};
use tools_platform::{invoke, path, read, write};

#[derive(Default)]
pub struct AtlasView {
    browser: browser::Browser,
    root: PathBuf,
    file: String,
    particle: bool,
    standalone: bool,
    canvas: canvas::Canvas,
    thumbnails: thumbnails::Grid,
    frames: Vec<String>,
    filtered_frames: Vec<usize>,
    filter: String,
    frame_list: crate::list_ui::ListState,
    selected: String,
    pending_frame: Option<String>,
    pixels: Option<scene::Pixels>,
    texture: Option<egui::TextureHandle>,
    motions: Vec<(String, String)>,
    animation: crate::asset_views::MotionPreview,
    selected_motion: usize,
}
impl AtlasView {
    pub fn focus_browser_search(&mut self) {
        self.browser.focus_search = true;
    }
    pub fn refresh_browser(&mut self, root: &Path) -> Result<(), String> {
        if self.browser.root != root {
            *self = Self::default();
        }
        self.browser.refresh(root)
    }

    pub fn show_browser(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.browser.root != root
            && let Err(error) = self.refresh_browser(root)
        {
            *status = error;
            return;
        }
        if let Some(file) = self.browser.show(ui, root, &self.file, status) {
            match self.open(root, &file) {
                Ok(()) => {
                    self.browser.record(&file);
                }
                Err(error) => {
                    *self = Self {
                        browser: std::mem::take(&mut self.browser),
                        ..Self::default()
                    };
                    *status = format!("{file}: {error}");
                }
            }
        }
    }

    pub(crate) fn show_first_frame(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
    ) -> Result<(), String> {
        let (owner, key) = self
            .motions
            .first()
            .ok_or("表示できるモーションがありません。")?;
        let source = serde_json::json!({
            "file": format!("./{}", self.file),
            "key": key,
            "armature_name": (!owner.is_empty()).then_some(owner),
        });
        self.animation.show_first_frame(ui, root, source)
    }

    pub fn open(&mut self, root: &Path, file: &str) -> Result<(), String> {
        let source = format!("./{file}");
        let path = AssetPath::new(&source, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
        if path.is_one_of(&["png", "jpg", "jpeg"]) {
            let pixels = scene::image(root, ImageSource::File { path, uv: None })?.0;
            *self = Self {
                browser: std::mem::take(&mut self.browser),
                root: root.into(),
                file: file.into(),
                pixels: Some(pixels),
                standalone: true,
                ..Self::default()
            };
            return Ok(());
        }
        let bytes = read::read_at(root, file, read::MAX_READ).map_err(|e| e.to_string())?;
        let mut motions = Vec::new();
        let mut frames = Vec::new();
        let mut particle = None;
        if file.to_ascii_lowercase().ends_with(".exportjson") {
            let document = tools_desktop::parse_export(&bytes, read::MAX_READ)?;
            if document.kind() == scene_logic::export::Kind::Widget {
                for key in document
                    .widget_actions()
                    .map_err(|e| format!("{e:?}"))?
                    .keys()
                {
                    motions.push((String::new(), (*key).to_owned()));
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
                        motions.push((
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
            let document = plist::parse(&bytes)?;
            match plist::kind(&document) {
                plist::Kind::Atlas => {
                    frames = scene_logic::atlas::plist_frame_geometry(&document)
                        .map_err(|e| format!("{file}: {e:?}"))?
                        .into_keys()
                        .collect();
                }
                plist::Kind::Particle => {
                    let source = AssetPath::new(&source, PathUse::Authoring)
                        .map_err(|e| format!("{e:?}"))?;
                    let texture = scene_logic::atlas::particle_texture_source(
                        &document,
                        source,
                        None,
                        PathUse::Authoring,
                    )
                    .map_err(|error| format!("{file}: particle texture: {error:?}"))?;
                    particle = Some(match texture {
                        scene_logic::atlas::ParticleTexture::Embedded(bytes) => {
                            scene::decode_embedded(root, &bytes)
                                .map_err(|error| format!("{file}: embedded image: {error}"))?
                        }
                        scene_logic::atlas::ParticleTexture::External(file) => {
                            let path = AssetPath::new(&file, PathUse::Authoring)
                                .map_err(|e| format!("{e:?}"))?;
                            scene::image(root, ImageSource::File { path, uv: None })?.0
                        }
                    });
                }
                plist::Kind::Unsupported => return Err(format!("{file}: 未対応のplist構造です")),
            }
        }
        self.pending_frame = frames.first().cloned();
        self.filtered_frames = (0..frames.len()).collect();
        self.frames = frames;
        self.motions = motions;
        self.selected_motion = 0;
        self.animation = Default::default();
        self.standalone = false;
        self.canvas = Default::default();
        self.thumbnails.clear();
        self.particle = particle.is_some();
        self.root = root.into();
        self.file = file.into();
        self.selected.clear();
        self.filter.clear();
        self.frame_list = Default::default();
        self.texture = None;
        self.pixels = particle;
        Ok(())
    }
    pub fn show(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.root != root || self.file.is_empty() {
            ui.label("画像・plist・ExportJson を選択してください。");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("パスをコピー").clicked() {
                ui.ctx().copy_text(format!("./{}", self.file));
                *status = "素材パスをコピーしました。".into();
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(self.file.rsplit('/').next().unwrap_or(&self.file))
                        .strong(),
                )
                .truncate(),
            )
            .on_hover_text(&self.file);
        });
        if self.file.to_ascii_lowercase().ends_with(".exportjson") {
            self.show_motion(ui, root, status);
            return;
        }
        if self.particle || self.standalone {
            if self.particle {
                ui.label("パーティクルの参照テクスチャ");
            }
            if let Some(pixels) = &self.pixels {
                let texture = self.texture.get_or_insert_with(|| {
                    ui.ctx().load_texture(
                        "particle-texture",
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|n| n as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions {
                            magnification: egui::TextureFilter::Nearest,
                            ..egui::TextureOptions::LINEAR
                        },
                    )
                });
                self.canvas.show(ui, texture, pixels);
            }
            return;
        }
        self.show_sprites(ui, root, status);
    }

    fn show_sprites(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let left_width = (rect.width() * 0.32).max(150.0).min(rect.width() * 0.48);
        let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(left_width, rect.height()));
        let right_rect =
            egui::Rect::from_min_max(egui::pos2(left_rect.right() + 8.0, rect.top()), rect.max);
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sprite-list")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sprite-preview")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        let search = crate::list_ui::search(
            &mut left,
            "sprite-search",
            &mut self.filter,
            "スプライト名を検索",
            false,
            false,
        );
        let mut chosen = self.pending_frame.take();
        let first_frame = chosen.is_some();
        if search.changed {
            let query = crate::list_ui::SearchQuery::new(&self.filter);
            self.filtered_frames.clear();
            self.filtered_frames.extend(
                self.frames
                    .iter()
                    .enumerate()
                    .filter_map(|(i, name)| query.matches(name).then_some(i)),
            );
        }
        let items = &self.filtered_frames;
        left.label(format!("表示 {} / {}件", items.len(), self.frames.len()));
        left.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.thumbnails.enabled, false, "名前");
            ui.selectable_value(&mut self.thumbnails.enabled, true, "サムネイル");
        });
        chosen = if self.thumbnails.enabled {
            self.thumbnails.show(
                &mut left,
                items,
                &self.frames,
                &self.selected,
                search.changed,
                |frame| sprite(root, &self.file, frame),
            )
        } else {
            self.frame_list.show_indexed(
                &mut left,
                items.len(),
                |row| {
                    let name = &self.frames[items[row]];
                    crate::list_ui::Item {
                        key: name,
                        label: name,
                        tooltip: name,
                    }
                },
                Some(&self.selected),
                &search,
                crate::list_ui::Options {
                    id: "sprite-rows",
                    row_height: 26.0,
                    max_height: None,
                    select_on_move: true,
                    reveal: false,
                },
            )
        }
        .or(chosen);
        if let Some(frame) = chosen {
            match sprite(root, &self.file, &frame) {
                Ok(pixels) => {
                    self.texture = Some(right.ctx().load_texture(
                        &frame,
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|n| n as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions {
                            magnification: egui::TextureFilter::Nearest,
                            ..egui::TextureOptions::LINEAR
                        },
                    ));
                    self.canvas.reset();
                    self.selected = frame;
                    self.pixels = Some(pixels);
                    if !first_frame {
                        status.clear();
                    }
                }
                Err(error) => {
                    self.pixels = None;
                    self.texture = None;
                    self.selected = frame;
                    *status = format!("{}: {error}", self.selected);
                }
            }
        }
        if let (Some(texture), Some(pixels)) = (&self.texture, &self.pixels) {
            right
                .add(egui::Label::new(egui::RichText::new(&self.selected).strong()).truncate())
                .on_hover_text(&self.selected);
            right.horizontal_wrapped(|ui| {
                if ui.button("名前をコピー").clicked() {
                    ui.ctx().copy_text(self.selected.clone());
                    *status = "スプライト名をコピーしました。".into();
                }
                if ui
                    .button("PNGを保存")
                    .on_hover_text("out/viewer に保存")
                    .clicked()
                {
                    *status = export(root, &self.selected, pixels).unwrap_or_else(|error| error);
                }
            });
            self.canvas.show(&mut right, texture, pixels);
        }
    }
}
impl AtlasView {
    fn show_motion(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut String) {
        if self.motions.is_empty() {
            ui.label("再生できるモーションがありません。");
            return;
        }
        let labels: Vec<_> = self
            .motions
            .iter()
            .map(|(owner, key)| {
                if owner.is_empty() {
                    key.clone()
                } else {
                    format!("{owner} / {key}")
                }
            })
            .collect();
        let keys: Vec<_> = (0..labels.len()).map(|index| index.to_string()).collect();
        let items: Vec<_> = keys
            .iter()
            .zip(&labels)
            .map(|(key, label)| crate::list_ui::Item {
                key,
                label,
                tooltip: label,
            })
            .collect();
        let selected = self.selected_motion.to_string();
        let width = ui.available_width().min(400.0);
        if let Some(index) = crate::widgets::choice_picker::choose(
            ui,
            "viewer-motion",
            &labels[self.selected_motion],
            Some(&selected),
            &items,
            width,
        ) && let Ok(index) = index.parse::<usize>()
            && index < self.motions.len()
        {
            self.selected_motion = index;
        }
        let (owner, key) = &self.motions[self.selected_motion];
        let source = serde_json::json!({"file":format!("./{}",self.file),"key":key,"armature_name":if owner.is_empty(){None}else{Some(owner)}});
        let preview = if self.browser.root == root {
            self.animation.show_viewer(ui, root, source)
        } else {
            self.animation.show_asset(ui, root, source)
        };
        if let Err(error) = preview {
            *status = format!("{}: {key}: {error}", self.file);
            return;
        }
        if ui
            .button("現在のフレームをPNG保存")
            .on_hover_text("表示中の範囲を out/viewer に保存")
            .clicked()
        {
            *status = self
                .animation
                .capture()
                .and_then(|pixels| export(root, key, &pixels))
                .unwrap_or_else(|e| e);
        }
    }
}
fn sprite(root: &Path, file: &str, frame: &str) -> Result<scene::Pixels, String> {
    let source = format!("./{file}");
    let path = AssetPath::new(&source, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
    scene::image(
        root,
        ImageSource::PlistSprite {
            path,
            sprite: frame,
            texture: None,
        },
    )
    .map(|pair| pair.0)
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
        write::atomic_write(
            root,
            &file,
            &bytes,
            write::WritePolicy::Authored {
                expected: None,
                overwrite: false,
            },
        )
        .map_err(|e| e.to_string())?;
        return Ok(file);
    }
    Err("No free export filename".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_atlas_displays_first_sprite_using_page_texture() {
        let root = std::env::temp_dir().join(format!("tools-viewer-page-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let (_, png) = tools_platform::invoke(
            &serde_json::json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        std::fs::write(root.join("assets/page.png"), png).unwrap();
        std::fs::write(root.join("assets/atlas.plist"), r#"<plist><dict><key>metadata</key><dict><key>realTextureFileName</key><string>C:/export/atlas.png</string><key>textureFileName</key><string>atlas.pvr.ccz</string></dict><key>frames</key><dict><key>page.png</key><dict><key>body.png</key><dict><key>frame</key><string>{{0,0},{4,4}}</string></dict></dict></dict></dict></plist>"#).unwrap();
        let mut viewer = AtlasView::default();
        let atlas = AssetPath::new("./assets/atlas.plist", PathUse::Authoring).unwrap();
        let first = scene::atlas_with_image(&root, atlas, "page.png/body.png", None, None).unwrap();
        let second =
            scene::atlas_with_image(&root, atlas, "page.png/body.png", None, None).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first.rgba, &second.rgba));
        viewer.open(&root, "assets/atlas.plist").unwrap();
        let mut status = String::new();
        let ctx = egui::Context::default();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| viewer.show(ui, &root, &mut status));
            },
        );
        assert!(status.is_empty(), "{status}");
        let texture = viewer.texture.as_ref().unwrap().id();
        assert!(ctx.tessellate(output.shapes, output.pixels_per_point).iter().any(|shape| matches!(&shape.primitive, egui::epaint::Primitive::Mesh(mesh) if mesh.texture_id == texture)));
        assert_eq!(viewer.pixels.as_ref().unwrap().rgba.as_ref(), &[255u8; 64]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
