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
use std::{collections::BTreeMap, path::Path};
use tools_desktop::{plist, scene};
use tools_platform::{path, read};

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
        let assets = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
        let files = read::list(
            &assets,
            &[".plist".into(), ".png".into(), ".jpg".into()],
            250_000,
            64,
        )
        .map_err(|e| e.to_string())?;
        let names: Vec<String> = files
            .iter()
            .filter_map(|v| v["path"].as_str())
            .map(|file| format!("./assets/{file}"))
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
        for dependency in dependencies.atlases {
            if let Some(atlas) = dependency.path {
                let bytes = read::read_at(
                    root,
                    &format!("assets/{}", atlas.relative()),
                    read::MAX_READ,
                )
                .map_err(|e| e.to_string())?;
                let parsed = plist::parse(&bytes)?;
                for name in scene_logic::atlas::plist_frame_geometry(&parsed)
                    .map_err(|e| format!("{e:?}"))?
                    .into_keys()
                {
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
                        .map_err(|e| format!("{e:?}"))?
                        .ok_or("Particle plist missing")?;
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
                        .map_err(|e| format!("{e:?}"))?;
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
                    result.extend(
                        FrameAnimationPart::from_particle_display(
                            draw,
                            &self.emitters[&key],
                            texture.size,
                            texture.id,
                        )
                        .map_err(|e| format!("{e:?}"))?,
                    );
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
        Ok((
            result,
            bounds
                .rect()
                .map_err(|e| format!("{e:?}"))?
                .unwrap_or_else(|| scene::centered([1.0, 1.0])),
        ))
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
