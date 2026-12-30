use scene_logic::{
    asset::{AssetPath, ImageSource, PathUse},
    document::{SceneDocument, VisualSources},
    drawing::{DrawPatch, Rect},
    edit::{AssetRef, Kind},
    uv::{TextureSize, UvRect},
    window::OutputLimits,
};
use serde_json::{Value, json};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};
use tools_platform::{invoke, path, read};
#[path = "../../../rust/documents/scene_formal.rs"]
mod scene_formal;

pub const LIMITS: OutputLimits = OutputLimits {
    max_side: 8192,
    max_pixels: 16_777_216,
};

#[derive(Clone)]
pub struct Pixels {
    pub size: [u32; 2],
    pub rgba: Arc<Vec<u8>>,
    digest: Arc<OnceLock<String>>,
}

impl Pixels {
    pub fn new(size: [u32; 2], rgba: Vec<u8>) -> Self {
        Self {
            size,
            rgba: Arc::new(rgba),
            digest: Arc::new(OnceLock::new()),
        }
    }

    pub fn digest(&self) -> &str {
        self.digest.get_or_init(|| read::digest(&self.rgba))
    }
}

pub fn decode(root: &Path, bytes: &[u8]) -> Result<Pixels, String> {
    decode_image(root, bytes, false)
}

pub fn decode_embedded(root: &Path, bytes: &[u8]) -> Result<Pixels, String> {
    decode_image(root, bytes, true)
}

fn decode_image(root: &Path, bytes: &[u8], embedded: bool) -> Result<Pixels, String> {
    let (meta, rgba) = invoke(
        &json!({"root":root,"operation":"image_decode","embedded":embedded}),
        bytes,
    )
    .map_err(|e| e.to_string())?;
    let size = ["width", "height"].map(|key| meta[key].as_u64().unwrap_or_default() as u32);
    Ok(Pixels::new(size, rgba))
}

fn asset_bytes(root: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let file = format!("assets/{relative}");
    read::read_at(root, &file, read::MAX_READ).map_err(|e| format!("{file}: {e}"))
}

pub fn encode_scene(root: &Path, text: &str) -> Result<String, String> {
    let value = crate::encode_wire_scene(
        root,
        tools_core::json::parse(text.as_bytes(), read::MAX_READ)?,
    )?;
    serde_json::to_string(&value).map_err(|error| error.to_string())
}

// Keep decoded pixels shared across scene changes, with a bounded LRU cache.
const IMAGE_CACHE_BYTES: usize = 128 * 1024 * 1024;
type Revision = (u64, SystemTime);

struct CacheEntry<T, K, R> {
    key: K,
    revision: R,
    value: T,
    bytes: u64,
}

struct ResourceCache<T, K = PathBuf, R = Revision> {
    entries: VecDeque<CacheEntry<T, K, R>>,
    bytes: u64,
    byte_limit: u64,
    entry_limit: usize,
}

impl<T: Clone, K: PartialEq, R: PartialEq> ResourceCache<T, K, R> {
    const fn new(byte_limit: u64, entry_limit: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            byte_limit,
            entry_limit,
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    fn get(&mut self, key: &K, revision: R) -> Option<T> {
        let index = self.entries.iter().position(|entry| &entry.key == key)?;
        let entry = self.entries.remove(index)?;
        if entry.revision != revision {
            self.bytes -= entry.bytes;
            return None;
        }
        let value = entry.value.clone();
        self.entries.push_back(entry);
        Some(value)
    }

    fn insert(&mut self, key: K, revision: R, value: T, bytes: u64) {
        if bytes >= self.byte_limit {
            return;
        }
        while self.bytes + bytes > self.byte_limit || self.entries.len() >= self.entry_limit {
            let evicted = self
                .entries
                .pop_front()
                .expect("nonempty cache exceeds its limit");
            self.bytes -= evicted.bytes;
        }
        self.entries.push_back(CacheEntry {
            key,
            revision,
            value,
            bytes,
        });
        self.bytes += bytes;
    }
}

static IMAGE_CACHE: Mutex<ResourceCache<Pixels>> =
    Mutex::new(ResourceCache::new(IMAGE_CACHE_BYTES as u64, 4096));

#[derive(PartialEq, Eq)]
struct RestoredKey {
    digest: String,
    page_size: [u32; 2],
    output: [u32; 2],
    copy: scene_logic::atlas::SpriteCopy,
}

static RESTORED_CACHE: Mutex<ResourceCache<Pixels, RestoredKey, ()>> =
    Mutex::new(ResourceCache::new(64 * 1024 * 1024, 2048));

pub fn clear_image_cache() {
    IMAGE_CACHE.lock().unwrap().clear();
    RESTORED_CACHE.lock().unwrap().clear();
    ATLAS_CACHE.with_borrow_mut(ResourceCache::clear);
}

fn file_image(root: &Path, relative: &str) -> Result<Pixels, String> {
    cached_image(root, relative, || {
        decode(root, &asset_bytes(root, relative)?)
            .map_err(|error| format!("assets/{relative}: {error}"))
    })
}

fn cached_image(
    root: &Path,
    relative: &str,
    load: impl FnOnce() -> Result<Pixels, String>,
) -> Result<Pixels, String> {
    let file = format!("assets/{relative}");
    let path = path::resolve(root, &file, true).map_err(|e| format!("{file}: {e}"))?;
    let metadata = path.metadata().map_err(|e| e.to_string())?;
    let revision = (
        metadata.len(),
        metadata.modified().map_err(|e| e.to_string())?,
    );
    let mut cache = IMAGE_CACHE.lock().unwrap();
    if let Some(pixels) = cache.get(&path, revision) {
        return Ok(pixels);
    }
    let pixels = load()?;
    cache.insert(path, revision, pixels.clone(), pixels.rgba.len() as u64);
    Ok(pixels)
}

fn crop_pixels(image: &Pixels, origin: [u32; 2], size: [u32; 2]) -> Vec<u8> {
    let mut output = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
    // Copy the half-open source rectangle row by row, using the source stride.
    for y in origin[1]..origin[1] + size[1] {
        let start = (y as usize * image.size[0] as usize + origin[0] as usize) * 4;
        output.extend_from_slice(&image.rgba[start..start + size[0] as usize * 4]);
    }
    output
}

struct ParsedAtlas {
    plist: Rc<scene_logic::plist::Value>,
    frames: Option<
        Result<BTreeMap<String, scene_logic::atlas::FrameGeometry>, scene_logic::atlas::FrameError>,
    >,
    dynamic_frames: OnceCell<
        Result<
            BTreeMap<String, scene_logic::atlas::AnimationFrameGeometry>,
            scene_logic::atlas::FrameError,
        >,
    >,
}

const ATLAS_CACHE_BYTES: u64 = 32 * 1024 * 1024;
thread_local! {
    static ATLAS_CACHE: RefCell<ResourceCache<Rc<ParsedAtlas>>> =
        const { RefCell::new(ResourceCache::new(ATLAS_CACHE_BYTES, 32)) };
}

fn parsed_atlas(root: &Path, relative: &str) -> Result<Rc<ParsedAtlas>, String> {
    let file = format!("assets/{relative}");
    let path = path::resolve(root, &file, true).map_err(|e| format!("{file}: {e}"))?;
    let metadata = path.metadata().map_err(|e| e.to_string())?;
    let revision = (
        metadata.len(),
        metadata.modified().map_err(|e| e.to_string())?,
    );
    ATLAS_CACHE.with_borrow_mut(|cache| {
        if let Some(atlas) = cache.get(&path, revision) {
            return Ok(atlas);
        }
        let raw = asset_bytes(root, relative)?;
        let plist = crate::plist::parse(&raw).map_err(|e| format!("{file}: {e}"))?;
        let frames = match crate::plist::kind(&plist) {
            crate::plist::Kind::Atlas => Some(scene_logic::atlas::plist_frame_geometry(&plist)),
            crate::plist::Kind::Particle => None,
            crate::plist::Kind::Unsupported => {
                return Err(format!(
                    "{file}: unsupported plist structure (MissingFrames)"
                ));
            }
        };
        let atlas = Rc::new(ParsedAtlas {
            plist,
            frames,
            dynamic_frames: OnceCell::new(),
        });
        cache.insert(path, revision, atlas.clone(), revision.0);
        Ok(atlas)
    })
}

// ExportJson config_file_path may contain both sprite atlases and particle
// emitters. Only valid atlases contribute frames to the sprite index.
pub fn atlas_frame_names(root: &Path, relative: &str) -> Result<Option<Vec<String>>, String> {
    let atlas = parsed_atlas(root, relative)?;
    atlas
        .frames
        .as_ref()
        .map(|frames| {
            frames
                .as_ref()
                .map(|frames| frames.keys().cloned().collect())
                .map_err(|error| format!("assets/{relative}: {error:?}"))
        })
        .transpose()
}

fn dynamic_atlas_context(export: AssetPath<'_>, atlas: AssetPath<'_>) -> bool {
    scene_logic::export::dynamic_frame_kind(export, atlas, "name_00.png").is_some()
}

impl ParsedAtlas {
    fn animation_frames(
        &self,
        export: AssetPath<'_>,
        atlas: AssetPath<'_>,
    ) -> Result<&BTreeMap<String, scene_logic::atlas::AnimationFrameGeometry>, String> {
        self.dynamic_frames
            .get_or_init(|| {
                scene_logic::atlas::animation_plist_frame_geometry(&self.plist, export, atlas)
            })
            .as_ref()
            .map_err(|error| format!("assets/{}: {error:?}", atlas.relative()))
    }
}

pub fn animation_atlas_frame_names(
    root: &Path,
    export: AssetPath<'_>,
    source: AssetPath<'_>,
) -> Result<Option<Vec<String>>, String> {
    if !dynamic_atlas_context(export, source) {
        return atlas_frame_names(root, source.relative());
    }
    let atlas = parsed_atlas(root, source.relative())?;
    if atlas.frames.is_none() {
        return Ok(None);
    }
    Ok(Some(
        atlas
            .animation_frames(export, source)?
            .keys()
            .cloned()
            .collect(),
    ))
}

fn atlas(
    root: &Path,
    source: AssetPath<'_>,
    sprite: &str,
    storage: Option<scene_logic::asset::TextureStorage>,
) -> Result<Pixels, String> {
    atlas_with_image(root, source, sprite, storage, None)
}

pub fn atlas_with_image(
    root: &Path,
    source: AssetPath<'_>,
    sprite: &str,
    storage: Option<scene_logic::asset::TextureStorage>,
    explicit_image: Option<AssetPath<'_>>,
) -> Result<Pixels, String> {
    atlas_with_context(root, source, sprite, storage, explicit_image, None)
}

pub fn animation_atlas_with_image(
    root: &Path,
    export: AssetPath<'_>,
    source: AssetPath<'_>,
    sprite: &str,
    explicit_image: Option<AssetPath<'_>>,
) -> Result<Pixels, String> {
    atlas_with_context(root, source, sprite, None, explicit_image, Some(export))
}

fn atlas_with_context(
    root: &Path,
    source: AssetPath<'_>,
    sprite: &str,
    storage: Option<scene_logic::asset::TextureStorage>,
    explicit_image: Option<AssetPath<'_>>,
    export: Option<AssetPath<'_>>,
) -> Result<Pixels, String> {
    use scene_logic::atlas::{AnimationFrameGeometry, AtlasTexture, plist_texture};
    let atlas = parsed_atlas(root, source.relative())?;
    let frames = atlas
        .frames
        .as_ref()
        .ok_or_else(|| format!("{}: particle plist has no sprite frames", source.relative()))?;
    let geometry = if let Some(export) = export
        && dynamic_atlas_context(export, source)
    {
        match atlas.animation_frames(export, source)?.get(sprite) {
            Some(AnimationFrameGeometry::Static(geometry)) => *geometry,
            Some(AnimationFrameGeometry::Dynamic(_)) => {
                return Err(format!("{sprite}: dynamic display has no restored image"));
            }
            None => return Err("Missing atlas sprite".into()),
        }
    } else {
        *frames
            .as_ref()
            .map_err(|error| format!("assets/{}: {error:?}", source.relative()))?
            .get(sprite)
            .ok_or("Missing atlas sprite")?
    };
    let page = match atlas.plist.as_ref() {
        scene_logic::plist::Value::Object(fields) => fields.get("frames").and_then(|frames| {
            let mut pages = scene_logic::atlas::atlas_page_names(frames);
            let first = pages.next()?;
            let group = sprite.split_once('/').map(|(group, _)| group);
            if group == Some(first) || pages.any(|name| Some(name) == group) {
                group
            } else if scene_logic::atlas::atlas_page_names(frames).count() == 1 {
                Some(first)
            } else {
                None
            }
        }),
        _ => None,
    };
    let page_stem = page.and_then(|name| name.rsplit_once('.').map(|(stem, _)| stem));
    let texture = plist_texture(&atlas.plist, source, storage, None, page_stem)
        .map_err(|e| format!("{}: {e:?}", source.relative()))?;
    let image = match texture {
        AtlasTexture::Embedded(bytes) => {
            cached_image(root, source.relative(), || decode_embedded(root, &bytes))
                .map_err(|error| format!("{}: embedded image: {error}", source.relative()))?
        }
        AtlasTexture::External(_) if explicit_image.is_some() => {
            file_image(root, explicit_image.unwrap().relative())?
        }
        AtlasTexture::External(paths) => {
            let selected = paths
                .select(|candidate| {
                    AssetPath::new(candidate, PathUse::Authoring)
                        .ok()
                        .and_then(|asset| {
                            let relative = asset.relative();
                            path::resolve(root, &format!("assets/{relative}"), true)
                                .ok()
                                .map(|_| relative.to_owned())
                        })
                })
                .map_err(|e| {
                    format!(
                        "{}: atlas texture lookup: {e:?}; candidates: {:?}",
                        source.relative(),
                        paths.tiers()
                    )
                })?;
            file_image(root, &selected)?
        }
    };
    let texture_size = TextureSize::new(image.size[0], image.size[1]).ok_or("Invalid texture")?;
    let frame = geometry.bind(texture_size).map_err(|e| format!("{e:?}"))?;
    let plan = frame
        .restore(texture_size, UvRect::FULL)
        .map_err(|e| format!("{e:?}"))?;
    let copy = plan.copy.ok_or("Empty atlas sprite")?;
    let key = RestoredKey {
        digest: image.digest().to_owned(),
        page_size: image.size,
        output: plan.output,
        copy,
    };
    let mut cache = RESTORED_CACHE.lock().unwrap();
    if let Some(pixels) = cache.get(&key, ()) {
        return Ok(pixels);
    }
    let cropped = crop_pixels(&image, copy.packed.origin(), copy.packed.size());
    let (_, rgba) = invoke(&json!({"root":root,"operation":"atlas","dimensions":plan.output,"source":copy.packed.size(),"origin":copy.origin,"turns":copy.rotation.upright_quarter_turns()}),cropped.as_slice()).map_err(|e| e.to_string())?;
    let pixels = Pixels::new(plan.output, rgba);
    cache.insert(key, (), pixels.clone(), pixels.rgba.len() as u64);
    Ok(pixels)
}

pub fn image(root: &Path, source: ImageSource<'_>) -> Result<(Pixels, UvRect), String> {
    match source {
        ImageSource::File { path, uv } => Ok((
            file_image(root, path.relative())?,
            uv.unwrap_or(UvRect::FULL),
        )),
        ImageSource::PlistSprite {
            path,
            sprite,
            texture,
        } => Ok((atlas(root, path, sprite, texture)?, UvRect::FULL)),
    }
}

pub fn centered(size: [f64; 2]) -> Rect {
    Rect {
        origin: size.map(|v| -v / 2.0),
        size,
    }
}

pub struct AssetImage {
    pub pixels: Pixels,
    pub bounds: Rect,
    pub patches: Vec<DrawPatch>,
}

impl AssetImage {
    pub fn preview_pixels(&self) -> Result<Pixels, String> {
        let [patch] = self.patches.as_slice() else {
            return Err("Expected a single preview image patch".into());
        };
        let [width, height] = self.pixels.size;
        let texture = TextureSize::new(width, height).ok_or("Invalid preview texture")?;
        let rect = patch.uv.pixels(texture).ok_or("Invalid preview UV")?;
        if rect.origin() == [0, 0] && rect.size() == self.pixels.size {
            return Ok(self.pixels.clone());
        }
        Ok(Pixels::new(
            rect.size(),
            crop_pixels(&self.pixels, rect.origin(), rect.size()),
        ))
    }
}

pub fn resolve_visual(
    root: &Path,
    kind: Kind,
    value: &Value,
    texture: u32,
) -> Result<Option<AssetImage>, String> {
    if kind == Kind::Window {
        let binding = scene_logic::document::WindowBinding::parse(value, PathUse::Runtime, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let images = binding
            .image_parts()
            .into_iter()
            .map(|source| image(root, source).map(|(pixels, _)| pixels))
            .collect::<Result<Vec<_>, _>>()?;
        let sizes = images
            .iter()
            .map(|pixels| {
                TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid window texture")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let output = binding
            .window
            .output_size(LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let layers = binding
            .layers(&sizes, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let mut sources = Vec::new();
        let mut data = Vec::new();
        let mut patches = Vec::new();
        for (index, patch) in layers {
            let crop = patch.uv.pixels(sizes[index]).ok_or("Invalid window crop")?;
            let mut rgba = crop_pixels(&images[index], crop.origin(), crop.size());
            let tile = std::array::from_fn(|axis| {
                if patch.repetitions[axis] == 1.0 {
                    patch.size[axis]
                } else {
                    crop.size()[axis]
                }
            });
            if tile != crop.size() {
                rgba = invoke(&json!({"root":root,"operation":"resize","source":crop.size(),"dimensions":tile}),rgba.as_slice()).map_err(|e| e.to_string())?.1;
            }
            patches.push(json!([
                sources.len(),
                patch.origin,
                patch.size,
                [0, 0, tile[0], tile[1]],
                false
            ]));
            sources.push(tile);
            data.extend(rgba);
        }
        let (_,rgba)=invoke(&json!({"root":root,"operation":"raster","dimensions":output,"sources":sources,"patches":patches}),data.as_slice()).map_err(|e|e.to_string())?;
        return Ok(Some(full_image(Pixels::new(output, rgba), texture)));
    }
    if kind == Kind::Button {
        let appearance = scene_logic::document::button_appearance(value, PathUse::Runtime)
            .map_err(|e| format!("{e:?}"))?;
        return button_image(root, appearance.idle, texture).map(Some);
    }
    if kind == Kind::Image
        && let Some(shape) =
            scene_logic::document::Shape::from_image(value).map_err(|error| format!("{error:?}"))?
    {
        // Sample pixel centers across the local bounding box.
        let extent = shape.render_size();
        if extent.iter().any(|side| !side.is_finite()) {
            return Err("図形の外寸が描画可能な範囲を超えています。".into());
        }
        // Cap raster resolution independently of the authored bounds.
        let [width, height] = extent.map(|n| n.ceil().min(8192.0) as u32);
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            for x in 0..width {
                rgba.extend(shape.sample([
                    (f64::from(x) + 0.5) / f64::from(width),
                    (f64::from(y) + 0.5) / f64::from(height),
                ]));
            }
        }
        let mut image = full_image(Pixels::new([width, height], rgba), texture);
        image.bounds = centered(shape.size);
        image.patches[0].local = centered(extent);
        return Ok(Some(image));
    }
    let source = if kind == Kind::Background {
        scene_logic::document::image_source(value, PathUse::Runtime, false)
            .map_err(|e| format!("{e:?}"))?
    } else {
        match scene_logic::document::visual_sources(kind, value, PathUse::Runtime)
            .map_err(|e| format!("{e:?}"))?
        {
            Some(VisualSources::Image(source)) => source,
            Some(VisualSources::Button { idle, .. }) => idle,
            Some(VisualSources::Toggle { off, on }) => {
                if value["default"] == "on" {
                    on
                } else {
                    off
                }
            }
            None => return Ok(None),
        }
    };
    let (pixels, mut uv) = image(root, source)?;
    let size = TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid texture")?;
    let bounds = if kind == Kind::Background {
        uv = UvRect::background_cover(size);
        centered([
            scene_logic::geometry::SCENE_WIDTH,
            scene_logic::geometry::SCENE_HEIGHT,
        ])
    } else {
        let crop = uv.pixels(size).ok_or("Empty UV crop")?;
        uv = crop.normalized(size).ok_or("Invalid UV crop")?;
        centered(crop.size().map(f64::from))
    };
    Ok(Some(AssetImage {
        pixels,
        bounds,
        patches: vec![DrawPatch {
            texture,
            local: bounds,
            uv,
            flip_x: false,
            repeat: None,
        }],
    }))
}

pub fn validate(root: &Path, scene: &SceneDocument, original: &str) -> Result<(), String> {
    validate_scene_ids(root, &scene.scene, original)?;
    let renamed = crate::scene_catalog::name(original) != Some(scene.scene.as_str());
    let overlays = scene_logic::document::resolve_overlays(scene, |name| {
        let file = crate::scene_catalog::resolve(root, name.as_str())?;
        if renamed && file == original {
            return Err(format!(
                "{file}: overlay references the Scene being renamed"
            ));
        }
        let raw = read::read_at(root, &file, read::MAX_READ)
            .map_err(|error| format!("{file}: {error}"))?;
        let value =
            crate::resolve_wire_scene(root, tools_core::json::parse(&raw, read::MAX_READ)?)?;
        SceneDocument::from_resolved_value(value, Some(name.as_str()))
    })
    .map_err(|error| error.to_string())?;
    for overlay in &overlays {
        validate_resources(root, overlay).map_err(|error| format!("{}: {error}", overlay.scene))?;
    }
    validate_resources(root, scene)
}

fn validate_resources(root: &Path, scene: &SceneDocument) -> Result<(), String> {
    scene_formal::validate(scene)?;
    let prepared = scene.prepare(LIMITS).map_err(|e| format!("{e:?}"))?;
    let dependencies = scene_logic::document::asset_dependencies(&prepared.layout)
        .map_err(|e| format!("{e:?}"))?;
    for (reference, node) in &prepared.layout.nodes {
        if reference.parts().0 == Kind::Image
            && scene_logic::document::Shape::from_image(node.data)
                .map_err(|error| format!("{}: {error:?}", reference.as_str()))?
                .is_some()
        {
            continue;
        }
        if reference.parts().0 == Kind::Cycle {
            for state in scene_logic::document::cycle_states(node.data, PathUse::Runtime)
                .map_err(|error| format!("{}: {error:?}", reference.as_str()))?
            {
                let (pixels, uv) = image(root, state.image)?;
                let size =
                    TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid texture")?;
                uv.pixels(size).ok_or("Invalid cycle button UV")?;
            }
        }
        if reference.parts().0 == Kind::Button {
            let appearance = scene_logic::document::button_appearance(node.data, PathUse::Runtime)
                .map_err(|e| format!("{e:?}"))?;
            button_image(root, appearance.pressed, 0)?;
        }
        if let Some(VisualSources::Toggle { off, on }) =
            scene_logic::document::visual_sources(reference.parts().0, node.data, PathUse::Runtime)
                .map_err(|e| format!("{e:?}"))?
        {
            for source in [off, on] {
                let (pixels, uv) = image(root, source)?;
                let size =
                    TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid texture")?;
                uv.pixels(size).ok_or("Invalid toggle UV")?;
            }
        }
        resolve_visual(root, reference.parts().0, node.data, 0)
            .map_err(|e| format!("{}: {e}", reference.as_str()))?;
        if let Some(resources) = dependencies.get(reference) {
            for resource in resources {
                if resource.role == scene_logic::loading::Role::Font {
                    continue;
                }
                path::resolve(root, &format!("assets/{}", resource.path), true)
                    .map_err(|e| format!("{}: {}: {e}", reference.as_str(), resource.path))?;
            }
        }
    }
    Ok(())
}

pub fn root_record<'a>(value: &'a mut Value, reference: &AssetRef) -> Option<&'a mut Value> {
    let (kind, name) = reference.parts();
    let assets = value.get_mut("assets")?;
    let registry = match kind {
        Kind::Image => assets.get_mut("ui")?.get_mut("image")?,
        Kind::Button => assets.get_mut("ui")?.get_mut("button")?,
        Kind::Toggle => assets.get_mut("ui")?.get_mut("toggle button")?,
        Kind::Cycle => assets.get_mut("ui")?.get_mut("cycle button")?,
        Kind::Window => assets.get_mut("ui")?.get_mut("window")?,
        Kind::Animation => assets.get_mut("animation")?,
        Kind::Background => assets.get_mut("background")?,
        Kind::Bgm => assets.get_mut("bgm")?,
        Kind::Se => assets.get_mut("se")?,
    };
    registry.get_mut(name)
}

pub fn raster_label(
    root: &Path,
    label: scene_logic::text::Label<'_>,
) -> Result<(scene_logic::text::Raster, Pixels), String> {
    let raw = asset_bytes(root, label.font().relative())?;
    let request = json!({"root":root,"operation":"font","text":label.text(),"font_size":label.font_size(),"face":label.font().face(),"spacing":label.line_spacing(),"color":label.rgba()});
    raster_text(request, &raw)
}

pub fn raster_widget_label(
    root: &Path,
    label: &scene_logic::export::WidgetLabel<'_>,
    font: &eframe::egui::FontData,
) -> Result<Pixels, String> {
    let request = json!({"root":root,"operation":"font","text":label.text,"font_size":label.font_size,
        "face":font.index,"spacing":0,"color":label.color});
    raster_text(request, font.font.as_ref()).map(|(_, pixels)| pixels)
}

fn raster_text(
    mut request: Value,
    raw: &[u8],
) -> Result<(scene_logic::text::Raster, Pixels), String> {
    let (meta, _) = invoke(&request, raw).map_err(|e| e.to_string())?;
    let bounds = serde_json::from_value(meta["bounds"].clone()).map_err(|e| e.to_string())?;
    let raster =
        scene_logic::text::Raster::from_measured_bounds(bounds).map_err(|e| format!("{e:?}"))?;
    request["dimensions"] = json!(raster.size);
    request["origin"] = json!(raster.draw_origin);
    let (_, rgba) = invoke(&request, raw).map_err(|e| e.to_string())?;
    Ok((raster, Pixels::new(raster.size, rgba)))
}

fn full_image(pixels: Pixels, texture: u32) -> AssetImage {
    let bounds = centered(pixels.size.map(f64::from));
    AssetImage {
        pixels,
        bounds,
        patches: vec![DrawPatch {
            texture,
            local: bounds,
            uv: UvRect::FULL,
            flip_x: false,
            repeat: None,
        }],
    }
}

fn button_image(
    root: &Path,
    state: scene_logic::document::ButtonState<'_>,
    texture: u32,
) -> Result<AssetImage, String> {
    use scene_logic::{
        button::{ButtonError, Part, TextureRole},
        document::ButtonState,
    };
    let parts = state.image_parts();
    let mut images = Vec::new();
    for source in parts.into_iter().flatten() {
        images.push(image(root, source)?);
    }
    if let ButtonState::Repeated(repeat) = state {
        let mut index = 0;
        let geometry = repeat
            .compose(|_| {
                let (pixels, uv) = images.get(index).ok_or(ButtonError::Crop)?;
                index += 1;
                Ok(Part {
                    texture: TextureSize::new(pixels.size[0], pixels.size[1])
                        .ok_or(ButtonError::Crop)?,
                    uv: *uv,
                })
            })
            .map_err(|e| format!("{e:?}"))?;
        let sizes: Vec<_> = images.iter().map(|(pixel, _)| pixel.size).collect();
        let mut patches = Vec::new();
        for patch in geometry.patches {
            let slot = match patch.texture {
                TextureRole::Edge => 0,
                TextureRole::Repeat => 1,
                TextureRole::Right => 2,
            };
            let size = sizes[slot];
            let rect = patch
                .uv
                .pixels(TextureSize::new(size[0], size[1]).ok_or("Invalid button texture")?)
                .ok_or("Invalid button UV")?;
            let [x, y] = rect.origin();
            let [w, h] = rect.size();
            patches.push(json!([
                slot,
                [patch.x, 0],
                [patch.width, geometry.size[1]],
                [x, y, x + w, y + h],
                patch.flip_x
            ]));
        }
        let bytes: Vec<_> = images
            .into_iter()
            .flat_map(|(pixels, _)| pixels.rgba.as_ref().clone())
            .collect();
        let (_,rgba)=invoke(&json!({"root":root,"operation":"raster","dimensions":geometry.size,"sources":sizes,"patches":patches}),bytes.as_slice()).map_err(|e|e.to_string())?;
        return Ok(full_image(Pixels::new(geometry.size, rgba), texture));
    }
    let (pixels, uv) = images.pop().ok_or("Missing button image")?;
    let size = TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid button texture")?;
    let crop = uv.pixels(size).ok_or("Empty button UV")?;
    let uv = crop.normalized(size).ok_or("Invalid button UV")?;
    let bounds = centered(crop.size().map(f64::from));
    Ok(AssetImage {
        pixels,
        bounds,
        patches: vec![DrawPatch {
            texture,
            local: bounds,
            uv,
            flip_x: false,
            repeat: None,
        }],
    })
}

pub fn edited_value(previous: &Value, next: SceneDocument) -> Result<Value, String> {
    let mut value = serde_json::to_value(next).map_err(|e| e.to_string())?;
    // Authored scroll registration order controls overlapping input priority.
    if let (Some(old), Some(groups)) = (
        previous["scroll_groups"].as_object(),
        value
            .get_mut("scroll_groups")
            .and_then(Value::as_object_mut),
    ) {
        let mut ordered = serde_json::Map::new();
        for name in old.keys() {
            if let Some(group) = groups.shift_remove(name) {
                ordered.insert(name.clone(), group);
            }
        }
        ordered.append(groups);
        *groups = ordered;
    }
    Ok(value)
}

pub fn record<'a>(
    value: &'a mut Value,
    reference: &AssetRef,
    layout: &scene_logic::layout::SceneLayout<'_, Value>,
) -> Option<&'a mut Value> {
    if let Some(owner) = layout.nodes.get(reference)?.owner.as_ref() {
        let parent = record(value, owner, layout)?;
        let (kind, name) = reference.parts();
        let group = match kind {
            Kind::Image => "image",
            Kind::Button => "button",
            Kind::Toggle => "toggle button",
            Kind::Cycle => "cycle button",
            Kind::Window => "window",
            Kind::Animation => "animation",
            _ => return None,
        };
        let events = if owner.parts().0 == Kind::Cycle {
            parent
                .get_mut("states")?
                .as_array_mut()?
                .iter_mut()
                .filter_map(|state| state.get_mut("events")?.as_array_mut())
                .flatten()
                .collect::<Vec<_>>()
        } else {
            parent
                .get_mut("events")?
                .as_array_mut()?
                .iter_mut()
                .collect()
        };
        return events
            .into_iter()
            .find(|event| {
                event["type"] == "show"
                    && event["asset"]["group"] == group
                    && event["asset"]["name"] == name
            })?
            .get_mut("asset")?
            .get_mut("data");
    }
    root_record(value, reference)
}

pub fn alternate_visual(
    root: &Path,
    kind: Kind,
    value: &Value,
    texture: u32,
) -> Result<Option<AssetImage>, String> {
    if kind == Kind::Button && value["press_scale"].is_null() {
        let appearance = scene_logic::document::button_appearance(value, PathUse::Runtime)
            .map_err(|e| format!("{e:?}"))?;
        return button_image(root, appearance.pressed, texture).map(Some);
    }
    if kind == Kind::Toggle {
        let mut value = value.clone();
        value["default"] = json!("on");
        return resolve_visual(root, kind, &value, texture);
    }
    Ok(None)
}

fn validate_scene_ids(root: &Path, name: &str, original: &str) -> Result<(), String> {
    let mut names = crate::scene_catalog::catalogue(root, Some(original))?;
    if names.insert(name.to_owned(), original.to_owned()).is_some() {
        return Err(format!("Scene名が重複しています: {name}"));
    }
    let entries = names
        .keys()
        .filter_map(|name| scene_logic::transition::SceneName::new(name));
    scene_logic::index::SceneIndex::build(entries, |bytes| {
        let hash = tools_core::resource::sha256(bytes);
        let mut digest = [0u8; 32];
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hash[index * 2..index * 2 + 2], 16).expect("SHA-256 hex");
        }
        digest
    })
    .map(|_| ())
    .map_err(|e| format!("Scene ID validation: {e:?}"))
}

pub fn move_asset(record: &mut Value, position: [f64; 2]) -> Result<(), String> {
    if let Some(binding) =
        scene_logic::document::IsometricBinding::parse(record).map_err(|e| format!("{e:?}"))?
    {
        binding
            .move_to(position)
            .and_then(|next| next.write(record))
            .map_err(|e| format!("{e:?}"))?;
    } else {
        record["px"] = json!(position[0]);
        record["py"] = json!(position[1]);
    }
    Ok(())
}
