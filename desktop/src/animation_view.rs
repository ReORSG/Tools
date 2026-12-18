use eframe::egui;
use scene_logic::{
    animation::particle::GravityEmitter,
    asset::{AssetPath, ImageSource, PathUse},
    document::FrameAnimationPart,
    drawing::{ContentBounds, Rect},
    export::{Catalog, DisplayAsset, ExportDocument, Kind, Sprite, SpriteIndex},
    uv::TextureSize,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tools_desktop::{plist, scene};
use tools_platform::{path, read};

type NamesByFilename = BTreeMap<String, Vec<String>>;
type AssetNames = (PathBuf, Arc<NamesByFilename>);
static ASSET_NAMES: Mutex<Option<AssetNames>> = Mutex::new(None);

pub(crate) fn clear_asset_names() {
    *ASSET_NAMES.lock().unwrap() = None;
}

fn asset_names(root: &Path) -> Result<Arc<NamesByFilename>, String> {
    let mut cache = ASSET_NAMES.lock().unwrap();
    if let Some((previous, names)) = cache.as_ref()
        && previous == root
    {
        return Ok(names.clone());
    }
    let assets = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
    let files = read::list(
        &assets,
        &[
            ".plist".into(),
            ".png".into(),
            ".jpg".into(),
            ".jpeg".into(),
            ".webp".into(),
        ],
        250_000,
        64,
    )
    .map_err(|e| e.to_string())?;
    let mut names = NamesByFilename::new();
    for file in files.iter().filter_map(|v| v["path"].as_str()) {
        let filename = file
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        names
            .entry(filename)
            .or_default()
            .push(format!("./assets/{file}"));
    }
    let names = Arc::new(names);
    *cache = Some((root.to_owned(), names.clone()));
    Ok(names)
}
// Catalog lookups use the authored filename, or that filename with an image
// extension. Keep every candidate for those names so ambiguity and tier
// precedence remain the same when building the catalog for a pose.
fn referenced_filenames(value: &Value, names: &mut BTreeSet<String>) {
    match value {
        Value::String(value) => {
            if value.is_empty() {
                return;
            }
            let filename = value
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            names.insert(filename.clone());
            names.insert(format!("{filename}.png"));
            names.insert(format!("{filename}.jpg"));
            names.insert(format!("{filename}.jpeg"));
            names.insert(format!("{filename}.webp"));
        }
        Value::Array(values) => {
            for value in values {
                referenced_filenames(value, names);
            }
        }
        Value::Object(values) => {
            for value in values.values() {
                referenced_filenames(value, names);
            }
        }
        _ => {}
    }
}

// Display and texture metadata can explicitly scope a sprite to an atlas
// independently of the ExportJson configuration list.
fn referenced_atlases<'a>(value: &'a Value, names: &mut BTreeSet<&'a str>) {
    match value {
        Value::Array(values) => {
            for value in values {
                referenced_atlases(value, names);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                if matches!(key.as_str(), "plist" | "plistFile") {
                    if let Some(name) = value.as_str().filter(|name| !name.is_empty()) {
                        names.insert(name);
                    }
                } else {
                    referenced_atlases(value, names);
                }
            }
        }
        _ => {}
    }
}

struct Texture {
    id: u32,
    size: TextureSize,
    handle: egui::TextureHandle,
    pixels: scene::Pixels,
}

pub struct Animation {
    document: ExportDocument,
    base: String,
    names: Vec<String>,
    frames: Vec<(String, String)>,
    key: String,
    owner: Option<String>,
    textures: BTreeMap<String, Texture>,
    emitters: BTreeMap<String, GravityEmitter>,
    last_pose: Option<(f64, Vec<FrameAnimationPart>, Rect)>,
}

impl Animation {
    pub fn load(root: &Path, value: &Value) -> Result<Self, String> {
        let base = value["file"]
            .as_str()
            .ok_or("Missing animation file")?
            .to_owned();
        let source = AssetPath::new(&base, PathUse::Runtime).map_err(|e| format!("{e:?}"))?;
        let bytes = read::read_at(
            root,
            &format!("assets/{}", source.relative()),
            read::MAX_READ,
        )
        .map_err(|e| e.to_string())?;
        let document = tools_desktop::parse_export(&bytes, read::MAX_READ)?;
        let index = asset_names(root)?;
        let mut filenames = BTreeSet::new();
        referenced_filenames(document.raw(), &mut filenames);
        if document.kind() == Kind::Armature {
            let atlas = scene_logic::export::default_armature_atlas(source)
                .map_err(|error| format!("{error:?}"))?;
            if let Some(stem) = atlas.strip_suffix(".plist") {
                filenames.insert(atlas.to_ascii_lowercase());
                filenames.insert(format!("{stem}.png").to_ascii_lowercase());
            }
        }
        let names: Vec<String> = filenames
            .iter()
            .filter_map(|name| index.get(name))
            .flatten()
            .cloned()
            .collect();
        let catalog = Catalog::new(
            source,
            names
                .iter()
                .filter_map(|name| AssetPath::new(name, PathUse::Runtime).ok()),
        )
        .map_err(|e| format!("{e:?}"))?;
        let dependencies = document
            .dependencies(source, &catalog)
            .map_err(|e| format!("{e:?}"))?;
        let mut frames = Vec::new();
        let mut seen = BTreeSet::new();
        let mut atlas_paths: Vec<_> = dependencies
            .atlases
            .iter()
            .filter_map(|dependency| dependency.path)
            .collect();
        let mut explicit_atlases = BTreeSet::new();
        referenced_atlases(document.raw(), &mut explicit_atlases);
        for reference in explicit_atlases {
            if let Some(atlas) = catalog
                .resolve(reference)
                .map_err(|e| format!("{base}: atlas reference {reference:?}: {e:?}"))?
            {
                atlas_paths.push(atlas);
            }
        }
        for atlas in atlas_paths {
            if !seen.insert(atlas.key().into_owned()) {
                continue;
            }
            if let Some(names) = scene::atlas_frame_names(root, atlas.relative())? {
                for name in names {
                    frames.push((format!("./assets/{}", atlas.relative()), name));
                }
            }
        }
        let key = value["key"]
            .as_str()
            .ok_or("Missing animation key")?
            .to_owned();
        Ok(Self {
            document,
            base,
            names,
            frames,
            key,
            owner: value["armature_name"].as_str().map(str::to_owned),
            textures: BTreeMap::new(),
            emitters: BTreeMap::new(),
            last_pose: None,
        })
    }

    pub fn gpu_pixels(&self) -> impl Iterator<Item = (u32, &scene::Pixels)> + '_ {
        self.textures
            .values()
            .map(|texture| (texture.id, &texture.pixels))
    }
    pub fn textures(&self) -> impl Iterator<Item = (u32, egui::TextureId)> + '_ {
        self.textures
            .values()
            .map(|texture| (texture.id, texture.handle.id()))
    }

    pub fn pose(
        &mut self,
        root: &Path,
        ctx: &egui::Context,
        elapsed: f64,
        next: &mut u32,
    ) -> Result<(Vec<FrameAnimationPart>, Rect), String> {
        if let Some((previous, parts, bounds)) = &self.last_pose
            && *previous == elapsed
        {
            return Ok((parts.clone(), *bounds));
        }
        let base = AssetPath::new(&self.base, PathUse::Runtime).map_err(|e| format!("{e:?}"))?;
        let catalog = Catalog::new(
            base,
            self.names
                .iter()
                .filter_map(|name| AssetPath::new(name, PathUse::Runtime).ok()),
        )
        .map_err(|e| format!("{e:?}"))?;
        let sprites = SpriteIndex::new(self.frames.iter().filter_map(|(name, frame)| {
            Some(Sprite {
                atlas: AssetPath::new(name, PathUse::Runtime).ok()?,
                frame,
            })
        }));
        let resolver = self
            .document
            .display_resolver()
            .map_err(|e| format!("{e:?}"))?;
        let mut result = Vec::new();
        let mut bounds = ContentBounds::default();
        if self.document.kind() == Kind::Armature {
            let movement = self
                .document
                .armature_movement(self.owner.as_deref(), &self.key)
                .map_err(|e| format!("{e:?}"))?;
            for draw in movement
                .render_pose(elapsed)
                .map_err(|e| format!("{e:?}"))?
                .draw
            {
                if draw.display.kind == 2 {
                    let name = draw
                        .display
                        .plist
                        .or(draw.display.name)
                        .ok_or("Missing particle reference")?;
                    let source = catalog
                        .resolve(name)
                        .map_err(|e| format!("{}: particle reference {name:?}: {e:?}", self.base))?
                        .ok_or_else(|| format!("{}: particle plist missing: {name}", self.base))?;
                    let key = source.relative().to_owned();
                    if !self.emitters.contains_key(&key) {
                        let bytes = read::read_at(root, &format!("assets/{key}"), read::MAX_READ)
                            .map_err(|e| e.to_string())?;
                        let plist = plist::parse(&bytes)?;
                        let emitter =
                            GravityEmitter::from_plist(&plist).map_err(|e| format!("{e:?}"))?;
                        let texture = scene_logic::atlas::particle_texture_source(
                            &plist,
                            source,
                            None,
                            PathUse::Runtime,
                        )
                        .map_err(|e| format!("{key}: particle texture: {e:?}"))?;
                        let pixels = match texture {
                            scene_logic::atlas::ParticleTexture::Embedded(bytes) => {
                                scene::decode(root, &bytes)?
                            }
                            scene_logic::atlas::ParticleTexture::External(file) => {
                                let path = AssetPath::new(&file, PathUse::Runtime)
                                    .map_err(|e| format!("{e:?}"))?;
                                scene::image(root, ImageSource::File { path, uv: None })?.0
                            }
                        };
                        self.textures
                            .insert(key.clone(), upload(ctx, &key, pixels, next)?);
                        self.emitters.insert(key.clone(), emitter);
                    }
                    let texture = &self.textures[&key];
                    let tint = scene_logic::animation::particle::owner_tint_bytes(draw.tint);
                    for particle in draw
                        .particles(&self.emitters[&key], texture.pixels.size)
                        .map_err(|e| format!("{e:?}"))?
                    {
                        if let Some(part) = FrameAnimationPart::from_particle(
                            particle,
                            texture.size,
                            texture.id,
                            tint,
                        ) {
                            // Particle quads use their texture extent centered on the sampled transform.
                            bounds
                                .include_transformed(
                                    scene::centered(texture.size.extent()),
                                    particle.matrix,
                                )
                                .map_err(|e| format!("{e:?}"))?;
                            result.push(part);
                        }
                    }
                    continue;
                }
                let binding = resolver
                    .armature_display(draw.display, &catalog, &sprites, PathUse::Runtime)
                    .map_err(|e| format!("{e:?}"))?;
                let texture = resolve_texture(root, ctx, binding.asset, &mut self.textures, next)?;
                if let Some(geometry) = draw
                    .geometry(binding, texture.size, texture.id)
                    .map_err(|e| format!("{e:?}"))?
                {
                    bounds
                        .include_transformed(geometry.patch.local, geometry.matrix)
                        .map_err(|e| format!("{e:?}"))?;
                    if let Some(part) = FrameAnimationPart::new(geometry, draw.tint, draw.blend) {
                        result.push(part);
                    }
                }
            }
        } else {
            let model = self.document.widget_model().map_err(|e| format!("{e:?}"))?;
            let action = model
                .action(&self.document, &self.key)
                .map_err(|e| format!("{e:?}"))?;
            let mut bindings = BTreeMap::new();
            for node in &model.nodes {
                if let Some(name) = node.image {
                    let binding = resolver
                        .resolve(name, None, &catalog, &sprites, PathUse::Runtime)
                        .map_err(|e| format!("{e:?}"))?;
                    let texture =
                        resolve_texture(root, ctx, binding.asset, &mut self.textures, next)?;
                    bindings.insert(name, (texture.id, texture.size));
                }
            }
            let pose = model
                .pose(&action, elapsed, |name| {
                    Ok(bindings.get(name).map(|(_, size)| size.extent()))
                })
                .map_err(|e| format!("{e:?}"))?;
            for draw in pose.draw {
                if let Some(name) = model.nodes[draw.node].image
                    && let Some((id, size)) = bindings.get(name)
                    && let Some(geometry) =
                        draw.geometry(*size, *id).map_err(|e| format!("{e:?}"))?
                {
                    bounds
                        .include_transformed(geometry.patch.local, geometry.matrix)
                        .map_err(|e| format!("{e:?}"))?;
                    if let Some(part) = FrameAnimationPart::new(
                        geometry,
                        [1.0, 1.0, 1.0, draw.alpha],
                        scene_logic::animation::DEFAULT_BLEND,
                    ) {
                        result.push(part);
                    }
                }
            }
        }
        let bounds = bounds
            .rect()
            .map_err(|e| format!("{e:?}"))?
            .unwrap_or_else(|| scene::centered([1.0, 1.0]));
        self.last_pose = Some((elapsed, result.clone(), bounds));
        Ok((result, bounds))
    }
}

fn upload(
    ctx: &egui::Context,
    key: &str,
    pixels: scene::Pixels,
    next: &mut u32,
) -> Result<Texture, String> {
    let size =
        TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid animation texture")?;
    let handle = ctx.load_texture(
        key,
        egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
        egui::TextureOptions::LINEAR,
    );
    let id = *next;
    *next = next.checked_add(1).ok_or("Texture ID overflow")?;
    Ok(Texture {
        id,
        size,
        handle,
        pixels,
    })
}
fn resolve_texture<'a>(
    root: &Path,
    ctx: &egui::Context,
    asset: DisplayAsset<'_>,
    textures: &'a mut BTreeMap<String, Texture>,
    next: &mut u32,
) -> Result<&'a Texture, String> {
    let (key, source) = match asset {
        DisplayAsset::File(path) => (
            path.relative().to_owned(),
            ImageSource::File { path, uv: None },
        ),
        DisplayAsset::Atlas(sprite) => (
            format!("{}#{}", sprite.atlas.relative(), sprite.frame),
            ImageSource::PlistSprite {
                path: sprite.atlas,
                sprite: sprite.frame,
                texture: None,
            },
        ),
    };
    if !textures.contains_key(&key) {
        let (pixels, _) = scene::image(root, source)?;
        textures.insert(key.clone(), upload(ctx, &key, pixels, next)?);
    }
    Ok(&textures[&key])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn animation_renders_explicit_atlas_and_particle_dependencies() {
        let root =
            std::env::temp_dir().join(format!("tools-mixed-animation-{}", std::process::id()));
        let folder = root.join("assets/animation");
        fs::create_dir_all(&folder).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[64,64]}),
            &[255u8; 64 * 64 * 4][..],
        )
        .unwrap();
        fs::write(folder.join("hero.png"), png).unwrap();
        fs::write(folder.join("hero.plist"), r#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>frames</key><dict><key>body.png</key><dict><key>frame</key><string>{{0,0},{64,64}}</string></dict></dict>
            <key>metadata</key><dict><key>textureFileName</key><string>hero.png</string></dict>
        </dict></plist>"#).unwrap();
        fs::write(folder.join("spark.plist"), r#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>emitterType</key><integer>0</integer><key>maxParticles</key><integer>2</integer><key>particleLifespan</key><real>2</real>
            <key>textureFileName</key><string>hero.png</string>
        </dict></plist>"#).unwrap();
        let export = json!({
            "config_file_path":["spark.plist","spark.plist"],
            "config_png_path":["hero.png"],
            "texture_data":[{"name":"body.png","plistFile":""}],
            "armature_data":[{"name":"hero","bone_data":[{"name":"body","display_data":[
                {"name":"body.png","plist":"hero.plist"},{"name":"spark.plist","plist":"","displayType":2}
            ]}]}],
            "animation_data":[{"name":"hero","mov_data":[{"name":"flash","dr":300,
                "mov_bone_data":[{"name":"body","frame_data":[{"fi":0,"dI":0,"x":1000},{"fi":60,"dI":1}]}]
            }]}]
        });
        fs::write(folder.join("hero.ExportJson"), export.to_string()).unwrap();
        let mut animation = Animation::load(
            &root,
            &json!({"file":"./assets/animation/hero.ExportJson","key":"flash"}),
        )
        .unwrap();
        assert_eq!(
            animation.frames,
            [("./assets/animation/hero.plist".into(), "body.png".into())]
        );
        let ctx = egui::Context::default();
        let mut next = 0;
        let (sprite, _) = animation.pose(&root, &ctx, 0.0, &mut next).unwrap();
        assert_eq!(sprite.len(), 1);
        let mut preview = crate::other_views::MotionPreview::default();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 680.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    preview
                        .show_asset(
                            ui,
                            &root,
                            json!({"file":"./assets/animation/hero.ExportJson","key":"flash"}),
                        )
                        .unwrap();
                });
            },
        );
        assert!(
            preview
                .capture()
                .as_ref()
                .unwrap()
                .rgba
                .chunks_exact(4)
                .any(|pixel| pixel[3] != 0),
            "preview must contain rendered sprite pixels"
        );
        let (particle, _) = animation.pose(&root, &ctx, 1.5, &mut next).unwrap();
        assert!(
            !particle.is_empty(),
            "particle display must render after its visible interval starts"
        );
        assert!(animation.emitters.contains_key("animation/spark.plist"));
        fs::write(
            folder.join("empty.plist"),
            "<plist><dict><key>frames</key><dict/></dict></plist>",
        )
        .unwrap();
        let error = scene::atlas_frame_names(&root, "animation/empty.plist").unwrap_err();
        assert!(error.contains("assets/animation/empty.plist") && error.contains("MissingFrames"));
        fs::remove_dir_all(root).unwrap();
    }
}
