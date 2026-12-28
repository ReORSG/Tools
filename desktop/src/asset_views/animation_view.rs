use eframe::egui;
use scene_logic::{
    animation::particle::{GravityEmitter, ParticleError},
    asset::{AssetPath, ImageSource, PathUse},
    document::FrameAnimationPart,
    drawing::{ContentBounds, Rect},
    export::{
        Catalog, DisplayAsset, DynamicDisplayKind, ExportDocument, Kind, Sprite, SpriteIndex,
    },
    uv::TextureSize,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};
use tools_desktop::{plist, scene};
use tools_platform::{path, read};

type NamesByFilename = BTreeMap<String, Vec<String>>;
type AssetNames = (PathBuf, Arc<NamesByFilename>);
static ASSET_NAMES: Mutex<Option<AssetNames>> = Mutex::new(None);

pub(crate) fn clear_asset_names() {
    *ASSET_NAMES.lock().unwrap() = None;
}

pub(crate) fn asset_names(root: &Path) -> Result<Arc<NamesByFilename>, String> {
    let mut cache = ASSET_NAMES.lock().unwrap();
    if let Some((previous, names)) = cache.as_ref()
        && previous == root
    {
        return Ok(names.clone());
    }
    let assets = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
    let files = read::list_files(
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
    for entry in files {
        let file = entry.path;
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
            let stem = filename
                .rsplit_once('.')
                .map_or(filename.as_str(), |(stem, _)| stem);
            for extension in ["png", "jpg", "jpeg", "webp"] {
                names.insert(format!("{stem}.{extension}"));
            }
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

fn companion_image<'a>(
    atlas: AssetPath<'a>,
    atlases: &BTreeSet<AssetPath<'a>>,
    images: &BTreeSet<AssetPath<'a>>,
) -> Result<Option<AssetPath<'a>>, String> {
    let stem = Path::new(atlas.relative())
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let mut matches = images.iter().copied().filter(|image| {
        Path::new(image.relative())
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(stem))
    });
    if let Some(image) = matches.next() {
        if matches.next().is_some() {
            return Err(format!("ambiguous image for atlas {}", atlas.relative()));
        }
        return Ok(Some(image));
    }
    if atlases.len() == 1 && atlases.contains(&atlas) && images.len() == 1 {
        return Ok(images.first().copied());
    }
    Ok(None)
}

struct Texture {
    id: u32,
    last_used: u64,
    shared: Arc<SharedTexture>,
}

struct SharedTexture {
    size: TextureSize,
    handle: egui::TextureHandle,
    pixels: scene::Pixels,
}

impl std::ops::Deref for Texture {
    type Target = SharedTexture;
    fn deref(&self) -> &Self::Target {
        &self.shared
    }
}

type TextureCacheKey = (usize, [u32; 2], String);
thread_local! {
    static TEXTURES: std::cell::RefCell<BTreeMap<TextureCacheKey, Weak<SharedTexture>>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

pub struct Animation {
    document: ExportDocument,
    base: String,
    usage: PathUse,
    names: Vec<String>,
    frames: Vec<(String, String)>,
    atlas_images: BTreeMap<String, String>,
    key: String,
    dynamic_slots: BTreeMap<String, DynamicDisplayKind>,
    dynamic_content: BTreeMap<String, (Texture, [f64; 2])>,
    dynamic_controls: super::dynamic_preview::Controls,
    owner: Option<String>,
    textures: BTreeMap<String, Texture>,
    emitters: BTreeMap<String, GravityEmitter>,
    unsupported_emitters: BTreeSet<String>,
    warnings: BTreeSet<String>,
    last_pose: Option<(f64, Vec<FrameAnimationPart>, Rect)>,
    finished: bool,
    pose_sequence: u64,
}

impl Animation {
    pub fn load(root: &Path, value: &Value) -> Result<Self, String> {
        Self::load_with_usage(root, value, PathUse::Runtime)
    }

    pub fn load_authoring(root: &Path, value: &Value) -> Result<Self, String> {
        Self::load_with_usage(root, value, PathUse::Authoring)
    }

    fn load_with_usage(root: &Path, value: &Value, usage: PathUse) -> Result<Self, String> {
        let base = value["file"]
            .as_str()
            .ok_or("Missing animation file")?
            .to_owned();
        let source = AssetPath::new(&base, usage).map_err(|e| format!("{e:?}"))?;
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
                .filter_map(|name| AssetPath::new(name, usage).ok()),
        )
        .map_err(|e| format!("{e:?}"))?;
        let dependencies = document
            .dependencies(source, &catalog)
            .map_err(|e| format!("{e:?}"))?;
        let mut frames = Vec::new();
        let mut atlas_images = BTreeMap::new();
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
        let declared_images: BTreeSet<_> = dependencies
            .images
            .iter()
            .filter_map(|dependency| dependency.path)
            .collect();
        let declared_atlases: BTreeSet<_> = dependencies
            .atlases
            .iter()
            .filter_map(|dependency| dependency.path)
            .collect();
        for atlas in atlas_paths {
            if !seen.insert(atlas.key().into_owned()) {
                continue;
            }
            if let Some(names) = scene::animation_atlas_frame_names(root, source, atlas)? {
                let image = companion_image(atlas, &declared_atlases, &declared_images)
                    .map_err(|error| format!("{base}: {error}"))?;
                if let Some(image) = image {
                    atlas_images.insert(
                        atlas.relative().to_owned(),
                        format!("./assets/{}", image.relative()),
                    );
                }
                for name in names {
                    frames.push((format!("./assets/{}", atlas.relative()), name));
                }
            }
        }
        let key = value["key"]
            .as_str()
            .ok_or("Missing animation key")?
            .to_owned();
        let owner = value["armature_name"].as_str().map(str::to_owned);
        let dynamic_slots = if document.kind() == Kind::Armature {
            let sprites = SpriteIndex::new(frames.iter().filter_map(|(name, frame)| {
                Some(Sprite {
                    atlas: AssetPath::new(name, usage).ok()?,
                    frame,
                })
            }));
            document
                .armature_movement_for_preview(owner.as_deref(), &key)
                .map_err(|error| format!("{error:?}"))?
                .dynamic_slots(
                    source,
                    &document
                        .display_resolver()
                        .map_err(|error| format!("{error:?}"))?,
                    &catalog,
                    &sprites,
                    usage,
                )
                .map_err(|error| format!("{error:?}"))?
                .into_iter()
                .map(|slot| (slot.bone.to_owned(), slot.kind))
                .collect()
        } else {
            BTreeMap::new()
        };
        Ok(Self {
            document,
            base,
            usage,
            names,
            frames,
            atlas_images,
            key,
            owner,
            dynamic_slots,
            dynamic_content: BTreeMap::new(),
            dynamic_controls: Default::default(),
            textures: BTreeMap::new(),
            emitters: BTreeMap::new(),
            unsupported_emitters: BTreeSet::new(),
            warnings: BTreeSet::new(),
            last_pose: None,
            finished: false,
            pose_sequence: 0,
        })
    }

    pub fn gpu_pixels(&self) -> impl Iterator<Item = (u32, &scene::Pixels)> + '_ {
        self.textures
            .values()
            .chain(self.dynamic_content.values().map(|(texture, _)| texture))
            .map(|texture| (texture.id, &texture.pixels))
    }
    pub fn textures(&self) -> impl Iterator<Item = (u32, egui::TextureId)> + '_ {
        self.textures
            .values()
            .chain(self.dynamic_content.values().map(|(texture, _)| texture))
            .map(|texture| (texture.id, texture.handle.id()))
    }

    pub fn show_dynamic_controls(&mut self, ui: &mut egui::Ui, root: &Path, next: &mut u32) {
        if self.dynamic_slots.is_empty() {
            return;
        }
        let mut controls = std::mem::take(&mut self.dynamic_controls);
        controls.show(ui, root, self, next);
        self.dynamic_controls = controls;
    }

    pub fn dynamic_slots(&self) -> impl Iterator<Item = (&str, DynamicDisplayKind)> {
        self.dynamic_slots
            .iter()
            .map(|(bone, kind)| (bone.as_str(), *kind))
    }

    pub fn set_dynamic_content(
        &mut self,
        ctx: &egui::Context,
        bone: &str,
        pixels: Option<scene::Pixels>,
        pivot: [f64; 2],
        next: &mut u32,
    ) -> Result<(), String> {
        if !self.dynamic_slots.contains_key(bone) {
            return Err(format!("{bone}: unknown dynamic display slot"));
        }
        if !pivot.into_iter().all(f64::is_finite) {
            return Err("Invalid dynamic display anchor".into());
        }
        if let Some(pixels) = pixels {
            let texture = upload(ctx, bone, pixels, next)?;
            self.dynamic_content
                .insert(bone.to_owned(), (texture, pivot));
        } else {
            self.dynamic_content.remove(bone);
        }
        self.last_pose = None;
        Ok(())
    }

    pub fn warnings(&self) -> impl Iterator<Item = &str> {
        self.warnings.iter().map(String::as_str)
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn pose(
        &mut self,
        root: &Path,
        ctx: &egui::Context,
        elapsed: f64,
        next: &mut u32,
    ) -> Result<(Vec<FrameAnimationPart>, Rect), String> {
        if let Some((previous, parts, bounds)) = &self.last_pose
            && (*previous == elapsed || (self.finished && elapsed >= *previous))
        {
            return Ok((parts.clone(), *bounds));
        }
        let base = AssetPath::new(&self.base, self.usage).map_err(|e| format!("{e:?}"))?;
        let catalog = Catalog::new(
            base,
            self.names
                .iter()
                .filter_map(|name| AssetPath::new(name, self.usage).ok()),
        )
        .map_err(|e| format!("{e:?}"))?;
        let sprites = SpriteIndex::new(self.frames.iter().filter_map(|(name, frame)| {
            Some(Sprite {
                atlas: AssetPath::new(name, self.usage).ok()?,
                frame,
            })
        }));
        let resolver = self
            .document
            .display_resolver()
            .map_err(|e| format!("{e:?}"))?;
        let mut result = Vec::new();
        let mut bounds = ContentBounds::default();
        let mut used = BTreeSet::new();
        let finished;
        if self.document.kind() == Kind::Armature {
            let movement = self
                .document
                .armature_movement_for_preview(self.owner.as_deref(), &self.key)
                .map_err(|e| format!("{e:?}"))?;
            let pose = movement
                .render_pose(elapsed)
                .map_err(|e| format!("{e:?}"))?;
            finished = pose.finished;
            for draw in pose.draw {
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
                    if self.unsupported_emitters.contains(&key) {
                        continue;
                    }
                    if !self.emitters.contains_key(&key) {
                        let bytes = read::read_at(root, &format!("assets/{key}"), read::MAX_READ)
                            .map_err(|e| e.to_string())?;
                        let plist = plist::parse(&bytes)?;
                        let emitter = match GravityEmitter::from_plist(&plist) {
                            Ok(emitter) => emitter,
                            Err(ParticleError::UnsupportedMode) => {
                                self.warnings.insert(format!(
                                    "{key}: UnsupportedMode (particle display skipped)"
                                ));
                                self.unsupported_emitters.insert(key);
                                continue;
                            }
                            Err(error) => return Err(format!("{key}: {error:?}")),
                        };
                        let texture = scene_logic::atlas::particle_texture_source(
                            &plist, source, None, self.usage,
                        )
                        .map_err(|e| format!("{key}: particle texture: {e:?}"))?;
                        let pixels = match texture {
                            scene_logic::atlas::ParticleTexture::Embedded(bytes) => {
                                scene::decode_embedded(root, &bytes)
                                    .map_err(|error| format!("{key}: embedded image: {error}"))?
                            }
                            scene_logic::atlas::ParticleTexture::External(file) => {
                                let path = AssetPath::new(&file, self.usage)
                                    .map_err(|e| format!("{e:?}"))?;
                                scene::image(root, ImageSource::File { path, uv: None })?.0
                            }
                        };
                        self.textures
                            .insert(key.clone(), upload(ctx, &key, pixels, next)?);
                        self.emitters.insert(key.clone(), emitter);
                    }
                    let texture = &self.textures[&key];
                    used.insert(texture.id);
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
                let mut binding = resolver
                    .armature_display_for_export(base, draw.display, &catalog, &sprites, self.usage)
                    .map_err(|e| {
                        format!(
                            "{}: sprite {:?}, atlas {:?}: {e:?}",
                            self.base, draw.display.name, draw.display.plist
                        )
                    })?;
                if let Some(slot) = draw
                    .dynamic_slot(base, binding)
                    .map_err(|e| format!("{e:?}"))?
                {
                    if let Some((texture, pivot)) = self.dynamic_content.get(slot.bone)
                        && let Some(geometry) = draw
                            .dynamic_geometry(texture.size, *pivot, texture.id)
                            .map_err(|e| format!("{e:?}"))?
                    {
                        bounds
                            .include_transformed(geometry.patch.local, geometry.matrix)
                            .map_err(|e| format!("{e:?}"))?;
                        if let Some(part) = FrameAnimationPart::new(geometry, draw.tint, draw.blend)
                        {
                            result.push(part);
                        }
                    }
                    continue;
                }
                let texture = resolve_texture(
                    root,
                    ctx,
                    (base, self.usage),
                    binding.asset,
                    &self.atlas_images,
                    &mut self.textures,
                    next,
                )?;
                used.insert(texture.id);
                if self.usage == PathUse::Authoring
                    && binding.validate_extent(texture.size).is_err()
                {
                    self.warnings.insert(format!(
                        "{}: {:?}: texture dimensions {:?} differ from restored {:?}",
                        self.base,
                        draw.display.name,
                        binding.declared_extent,
                        texture.size.extent()
                    ));
                    binding.declared_extent = [None; 2];
                }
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
            for (index, node) in model.nodes.iter().enumerate() {
                if let Some(name) = node.image {
                    let binding = resolver
                        .resolve(name, None, &catalog, &sprites, self.usage)
                        .map_err(|e| format!("{}: widget image {name:?}: {e:?}", self.base))?;
                    let texture = resolve_texture(
                        root,
                        ctx,
                        (base, self.usage),
                        binding.asset,
                        &self.atlas_images,
                        &mut self.textures,
                        next,
                    )?;
                    used.insert(texture.id);
                    bindings.insert(index, (texture.id, texture.size));
                } else if let Some(label) = &node.label {
                    let key = format!("widget-label:{index}");
                    if !self.textures.contains_key(&key) {
                        let font = crate::widgets::fonts::preview_font()
                            .ok_or("No preview font available")?;
                        let pixels = scene::raster_widget_label(root, label, font)?;
                        self.textures
                            .insert(key.clone(), upload(ctx, &key, pixels, next)?);
                    }
                    let texture = &self.textures[&key];
                    used.insert(texture.id);
                    bindings.insert(index, (texture.id, texture.size));
                }
            }
            let pose = model
                .pose_with_labels(&action, elapsed, |index, _| {
                    Ok(bindings.get(&index).map(|(_, size)| size.extent()))
                })
                .map_err(|e| format!("{e:?}"))?;
            finished = pose.finished;
            for draw in pose.draw {
                if let Some((id, size)) = bindings.get(&draw.node)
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
        self.finished = finished;
        self.retain_render_cache(&used, 64 * 1024 * 1024, 2048);
        Ok((result, bounds))
    }

    fn retain_render_cache(&mut self, used: &BTreeSet<u32>, byte_limit: usize, entry_limit: usize) {
        self.pose_sequence = self.pose_sequence.wrapping_add(1);
        let mut bytes = 0usize;
        for texture in self.textures.values_mut() {
            bytes = bytes.saturating_add(texture.pixels.rgba.len());
            if used.contains(&texture.id) {
                texture.last_used = self.pose_sequence;
            }
        }
        if bytes <= byte_limit && self.textures.len() <= entry_limit {
            return;
        }
        let mut eviction: Vec<_> = self
            .textures
            .iter()
            .filter(|(_, texture)| !used.contains(&texture.id))
            .map(|(key, texture)| (texture.last_used, key.clone()))
            .collect();
        eviction.sort_unstable();
        for (_, key) in eviction {
            if bytes <= byte_limit && self.textures.len() <= entry_limit {
                break;
            }
            if let Some(texture) = self.textures.remove(&key) {
                bytes = bytes.saturating_sub(texture.pixels.rgba.len());
                self.emitters.remove(&key);
            }
        }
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
    let id = *next;
    *next = next.checked_add(1).ok_or("Texture ID overflow")?;
    let manager = Arc::as_ptr(&ctx.tex_manager()) as usize;
    let cache_key = (manager, pixels.size, pixels.digest().to_owned());
    let shared = TEXTURES.with_borrow_mut(|cache| {
        cache.retain(|_, texture| texture.strong_count() != 0);
        if let Some(texture) = cache.get(&cache_key).and_then(Weak::upgrade) {
            return texture;
        }
        let handle = ctx.load_texture(
            key,
            egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
            egui::TextureOptions::LINEAR,
        );
        let texture = Arc::new(SharedTexture {
            size,
            handle,
            pixels,
        });
        cache.insert(cache_key, Arc::downgrade(&texture));
        texture
    });
    Ok(Texture {
        id,
        last_used: 0,
        shared,
    })
}
fn resolve_texture<'a>(
    root: &Path,
    ctx: &egui::Context,
    (export, usage): (AssetPath<'_>, PathUse),
    asset: DisplayAsset<'_>,
    atlas_images: &BTreeMap<String, String>,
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
        let pixels = match asset {
            DisplayAsset::Atlas(sprite) => {
                let explicit = atlas_images
                    .get(sprite.atlas.relative())
                    .map(|name| {
                        AssetPath::new(name, usage).map_err(|error| format!("{name}: {error:?}"))
                    })
                    .transpose()?;
                scene::animation_atlas_with_image(
                    root,
                    export,
                    sprite.atlas,
                    sprite.frame,
                    explicit,
                )?
            }
            DisplayAsset::File(_) => scene::image(root, source)?.0,
        };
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
    fn identical_animation_textures_share_pixels_and_gpu_handles() {
        let ctx = egui::Context::default();
        let mut next = 0;
        let first = upload(
            &ctx,
            "first",
            scene::Pixels::new([1, 1], vec![10, 20, 30, 255]),
            &mut next,
        )
        .unwrap();
        let second = upload(
            &ctx,
            "second",
            scene::Pixels::new([1, 1], vec![10, 20, 30, 255]),
            &mut next,
        )
        .unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(first.handle.id(), second.handle.id());
        assert!(Arc::ptr_eq(&first.pixels.rgba, &second.pixels.rgba));
        let weak = Arc::downgrade(&first.shared);
        drop(first);
        assert!(weak.upgrade().is_some());
        drop(second);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn widget_labels_render_and_reuse_raster_texture() {
        let root = std::env::temp_dir().join(format!("tools-widget-label-{}", std::process::id()));
        let folder = root.join("assets/animation");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("label.ExportJson"), json!({
            "widgetTree":{"classname":"Panel","options":{"width":100,"height":80},
                "children":[{"classname":"Label","options":{"name":"caption","width":60,
                    "height":20,"text":"Loading","fontSize":16}}]},
            "animation":{"actionlist":[{"name":"action","actionnodelist":[
                {"name":"caption","actionframelist":[{"frameid":0},{"frameid":60,"positionx":10}]}
            ]}]}
        }).to_string()).unwrap();
        let mut animation = Animation::load(
            &root,
            &json!({"file":"./assets/animation/label.ExportJson","key":"action"}),
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut next = 0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let (first, _) = animation.pose(&root, ctx, 0., &mut next).unwrap();
            assert_eq!(first.len(), 1);
            let (texture, pixels) = animation.gpu_pixels().next().unwrap();
            assert!(
                pixels
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 0)
            );
            let (later, _) = animation.pose(&root, ctx, 0.5, &mut next).unwrap();
            assert_eq!(later.len(), 1);
            assert_eq!(animation.gpu_pixels().next().unwrap().0, texture);
            assert_eq!(animation.gpu_pixels().count(), 1);
            let (finished, _) = animation.pose(&root, ctx, 2., &mut next).unwrap();
            assert!(animation.finished());
            assert_eq!(finished.len(), 1);
            assert_eq!(
                animation
                    .pose(&root, ctx, 1000., &mut next)
                    .unwrap()
                    .0
                    .len(),
                1
            );
            assert_eq!(animation.last_pose.as_ref().unwrap().0, 2.0);
            for key in ["unused-a", "unused-b"] {
                animation.textures.insert(
                    key.into(),
                    upload(
                        ctx,
                        key,
                        scene::Pixels::new([1, 1], vec![255; 4]),
                        &mut next,
                    )
                    .unwrap(),
                );
            }
            animation.retain_render_cache(&BTreeSet::from([texture]), 1, 1);
            assert_eq!(animation.textures.len(), 1);
            assert_eq!(animation.gpu_pixels().next().unwrap().0, texture);
        });
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dynamic_chain_slots_skip_placeholder_pixels_and_render_independent_content() {
        let root = std::env::temp_dir().join(format!("tools-dynamic-chain-{}", std::process::id()));
        let folder = root.join("assets/animation");
        fs::create_dir_all(&folder).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        fs::write(folder.join("chain0.png"), png).unwrap();
        fs::write(
            folder.join("chain0.plist"),
            r#"<plist><dict><key>frames</key><dict>
            <key>name_00.png</key><dict><key>frame</key><string>{{0,0},{1,1}}</string>
            <key>sourceColorRect</key><string>{{-2,-2},{1,1}}</string></dict>
            <key>normal.png</key><dict><key>frame</key><string>{{0,0},{4,4}}</string></dict>
            </dict></dict></plist>"#,
        )
        .unwrap();
        let export = json!({
            "config_file_path":["chain0.plist"],
            "config_png_path":["chain0.png"],
            "armature_data":[{"name":"test","bone_data":[
                {"name":"name00","display_data":[{"name":"name_00.png"}]},
                {"name":"name01","x":30,"display_data":[{"name":"name_00.png"}]},
                {"name":"background","display_data":[{"name":"normal.png"}]}
            ]}],
            "animation_data":[{"name":"test","mov_data":[{"name":"go","dr":60,"mov_bone_data":[
                {"name":"name00","frame_data":[{"fi":0,"dI":0},{"fi":30,"dI":-1}]}
            ]}]}]
        });
        fs::write(folder.join("chain.ExportJson"), export.to_string()).unwrap();
        let ctx = egui::Context::default();
        let mut animation = Animation::load(
            &root,
            &json!({"file":"./assets/animation/chain.ExportJson","key":"go"}),
        )
        .unwrap();
        assert_eq!(animation.dynamic_slots().count(), 2);
        assert!(scene::atlas_frame_names(&root, "animation/chain0.plist").is_err());
        let mut next = 0;
        assert_eq!(
            animation.pose(&root, &ctx, 0.0, &mut next).unwrap().0.len(),
            1
        );
        animation
            .set_dynamic_content(
                &ctx,
                "name00",
                Some(scene::Pixels::new([2, 1], vec![255; 8])),
                [0.5, 0.5],
                &mut next,
            )
            .unwrap();
        assert_eq!(
            animation.pose(&root, &ctx, 0.0, &mut next).unwrap().0.len(),
            2
        );
        assert_eq!(
            animation
                .pose(&root, &ctx, 0.75, &mut next)
                .unwrap()
                .0
                .len(),
            1
        );
        animation
            .set_dynamic_content(
                &ctx,
                "name01",
                Some(scene::Pixels::new([3, 1], vec![255; 12])),
                [0.5, 0.5],
                &mut next,
            )
            .unwrap();
        assert_eq!(
            animation
                .pose(&root, &ctx, 0.75, &mut next)
                .unwrap()
                .0
                .len(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn animation_fixture(label: &str) -> (std::path::PathBuf, Value) {
        let root = std::env::temp_dir().join(format!(
            "tools-mixed-animation-{label}-{}",
            std::process::id()
        ));
        let folder = root.join("assets/animation");
        fs::create_dir_all(folder.join("textures")).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[64,64]}),
            &[255u8; 64 * 64 * 4][..],
        )
        .unwrap();
        fs::write(folder.join("textures/hero.png"), png).unwrap();
        fs::write(folder.join("hero.plist"), r#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>frames</key><dict><key>body.png</key><dict><key>frame</key><string>{{0,0},{64,64}}</string></dict></dict>
            <key>metadata</key><dict><key>textureFileName</key><string>hero.png</string></dict>
        </dict></plist>"#).unwrap();
        fs::write(folder.join("spark.plist"), r#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>emitterType</key><integer>0</integer><key>maxParticles</key><integer>2</integer><key>particleLifespan</key><real>2</real>
            <key>textureFileName</key><string>textures/hero.png</string>
        </dict></plist>"#).unwrap();
        let export = json!({
            "config_file_path":["spark.plist","spark.plist"],
            "config_png_path":["textures/hero.png"],
            "texture_data":[{"name":"body.png","plistFile":""}],
            "armature_data":[{"name":"hero","bone_data":[{"name":"body","display_data":[
                {"name":"sprites\\BODY.JPG","plist":"hero.plist"},{"name":"spark.plist","plist":"","displayType":2}
            ]}]}],
            "animation_data":[{"name":"hero","mov_data":[{"name":"flash","dr":300,
                "mov_bone_data":[{"name":"body","frame_data":[{"fi":0,"dI":0,"x":1000},{"fi":60,"dI":1}]}]
            }]}]
        });
        fs::write(folder.join("hero.ExportJson"), export.to_string()).unwrap();
        (root, export)
    }

    #[test]
    fn explicit_atlas_switches_from_sprite_to_gravity_particle() {
        let (root, _) = animation_fixture("gravity");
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
        let (particle, _) = animation.pose(&root, &ctx, 1.5, &mut next).unwrap();
        assert!(
            !particle.is_empty(),
            "particle display must render after its visible interval starts"
        );
        assert!(animation.emitters.contains_key("animation/spark.plist"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preview_capture_contains_visible_sprite_pixels() {
        let (root, mut viewer_export) = animation_fixture("viewer");
        let folder = root.join("assets/animation");
        let ctx = egui::Context::default();
        let mut preview = crate::asset_views::MotionPreview::default();
        viewer_export["texture_data"][0]["width"] = json!(12);
        fs::write(folder.join("viewer.ExportJson"), viewer_export.to_string()).unwrap();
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
                            json!({"file":"./assets/animation/viewer.ExportJson","key":"flash"}),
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
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn radius_renders_and_unsupported_modes_preserve_sprites_with_one_warning() {
        let (root, mut radius_export) = animation_fixture("radius");
        let folder = root.join("assets/animation");
        let ctx = egui::Context::default();
        let mut next = 0;
        let radius_settings = fs::read_to_string(folder.join("spark.plist"))
            .unwrap()
            .replace(
                "<key>emitterType</key><integer>0</integer>",
                "<key>emitterType</key><integer>1</integer><key>maxRadius</key><real>20</real><key>minRadius</key><real>4</real>",
            );
        fs::write(folder.join("radius.plist"), &radius_settings).unwrap();
        super::clear_asset_names();
        radius_export["config_file_path"] = json!(["hero.plist", "radius.plist"]);
        radius_export["armature_data"][0]["bone_data"][0]["display_data"][1] =
            json!({"name":"radius.plist","displayType":2});
        radius_export["armature_data"][0]["bone_data"].as_array_mut().unwrap().push(
            json!({"name":"background","display_data":[{"name":"body.png","plist":"hero.plist"}]})
        );
        fs::write(folder.join("radius.ExportJson"), radius_export.to_string()).unwrap();
        let mut radius = Animation::load(
            &root,
            &json!({"file":"./assets/animation/radius.ExportJson","key":"flash"}),
        )
        .unwrap();
        let (parts, _) = radius.pose(&root, &ctx, 1.5, &mut next).unwrap();
        assert!(
            parts.len() > 1,
            "Radius particles and the sprite must render"
        );
        assert!(radius.emitters.contains_key("animation/radius.plist"));
        assert_eq!(radius.warnings().count(), 0);
        fs::write(
            folder.join("radius.plist"),
            radius_settings.replace(
                "<key>emitterType</key><integer>1</integer>",
                "<key>emitterType</key><integer>2</integer>",
            ),
        )
        .unwrap();
        let mut radius = Animation::load(
            &root,
            &json!({"file":"./assets/animation/radius.ExportJson","key":"flash"}),
        )
        .unwrap();
        for time in [1.0, 1.5] {
            let (parts, _) = radius.pose(&root, &ctx, time, &mut next).unwrap();
            assert_eq!(
                parts.len(),
                1,
                "the sprite must render when a particle is unsupported"
            );
        }
        assert!(
            radius
                .unsupported_emitters
                .contains("animation/radius.plist")
        );
        assert_eq!(radius.warnings().count(), 1);
        assert!(
            radius
                .warnings()
                .next()
                .unwrap()
                .contains("UnsupportedMode")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn empty_atlas_reports_the_failing_path() {
        let root = std::env::temp_dir().join(format!("tools-empty-atlas-{}", std::process::id()));
        let folder = root.join("assets/animation");
        fs::create_dir_all(&folder).unwrap();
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
