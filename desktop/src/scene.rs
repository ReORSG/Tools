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
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};
use tools_platform::{invoke, path, read};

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
    let (meta, rgba) = invoke(&json!({"root":root,"operation":"image_decode"}), bytes)
        .map_err(|e| e.to_string())?;
    let size = ["width", "height"].map(|key| meta[key].as_u64().unwrap_or_default() as u32);
    Ok(Pixels::new(size, rgba))
}

fn asset_bytes(root: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let file = format!("assets/{relative}");
    read::read_at(root, &file, read::MAX_READ).map_err(|e| format!("{file}: {e}"))
}

pub fn encode_background_digest(root: &Path, text: &str) -> Result<String, String> {
    let mut value = scene_logic::json::parse_value(text)?;
    let Some(background) = value["assets"]["background"].get_mut("main") else {
        return Ok(text.to_owned());
    };
    let file = background["file"]
        .as_str()
        .and_then(|file| file.strip_prefix("./assets/"))
        .ok_or("Invalid background file")?;
    let digest = tools_core::resource::sha256(&asset_bytes(root, file)?);
    if background["sha256"].as_str() == Some(digest.as_str()) {
        return Ok(text.to_owned());
    }
    background["sha256"] = Value::String(digest);
    serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
}

// Keep decoded pixels shared across scene changes, with a bounded LRU cache.
const IMAGE_CACHE_BYTES: usize = 128 * 1024 * 1024;
struct CachedImage {
    path: PathBuf,
    revision: (u64, SystemTime),
    pixels: Pixels,
}
static IMAGE_CACHE: Mutex<VecDeque<CachedImage>> = Mutex::new(VecDeque::new());

pub fn clear_image_cache() {
    IMAGE_CACHE.lock().unwrap().clear();
    ATLAS_CACHE.with_borrow_mut(VecDeque::clear);
}

fn file_image(root: &Path, relative: &str) -> Result<Pixels, String> {
    cached_image(root, relative, || {
        decode(root, &asset_bytes(root, relative)?)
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
    if let Some(index) = cache.iter().position(|entry| entry.path == path) {
        let entry = cache.remove(index).unwrap();
        if entry.revision == revision {
            let pixels = entry.pixels.clone();
            cache.push_back(entry);
            return Ok(pixels);
        }
    }
    let pixels = load()?;
    let bytes = pixels.rgba.len();
    if bytes < IMAGE_CACHE_BYTES {
        while cache
            .iter()
            .map(|entry| entry.pixels.rgba.len())
            .sum::<usize>()
            + bytes
            > IMAGE_CACHE_BYTES
        {
            cache.pop_front();
        }
        cache.push_back(CachedImage {
            path,
            revision,
            pixels: pixels.clone(),
        });
    }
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
    frames: Option<BTreeMap<String, scene_logic::atlas::FrameGeometry>>,
}

type AtlasEntry = (PathBuf, (u64, SystemTime), Rc<ParsedAtlas>);
thread_local! {
    static ATLAS_CACHE: RefCell<VecDeque<AtlasEntry>> = const { RefCell::new(VecDeque::new()) };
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
        if let Some(index) = cache.iter().position(|entry| entry.0 == path) {
            let entry = cache.remove(index).unwrap();
            if entry.1 == revision {
                let atlas = entry.2.clone();
                cache.push_back(entry);
                return Ok(atlas);
            }
        }
        let raw = asset_bytes(root, relative)?;
        let plist = crate::plist::parse(&raw).map_err(|e| format!("{file}: {e}"))?;
        let frames = match crate::plist::kind(&plist) {
            crate::plist::Kind::Atlas => Some(
                scene_logic::atlas::plist_frame_geometry(&plist)
                    .map_err(|e| format!("{file}: {e:?}"))?,
            ),
            crate::plist::Kind::Particle => None,
            crate::plist::Kind::Unsupported => {
                return Err(format!(
                    "{file}: unsupported plist structure (MissingFrames)"
                ));
            }
        };
        let atlas = Rc::new(ParsedAtlas { plist, frames });
        const ATLAS_CACHE_BYTES: u64 = 32 * 1024 * 1024;
        if revision.0 < ATLAS_CACHE_BYTES {
            while cache.iter().map(|entry| entry.1.0).sum::<u64>() + revision.0 > ATLAS_CACHE_BYTES
                || cache.len() >= 32
            {
                cache.pop_front();
            }
            cache.push_back((path, revision, atlas.clone()));
        }
        Ok(atlas)
    })
}

// ExportJson config_file_path may contain both sprite atlases and particle
// emitters. Only valid atlases contribute frames to the sprite index.
pub fn atlas_frame_names(root: &Path, relative: &str) -> Result<Option<Vec<String>>, String> {
    Ok(parsed_atlas(root, relative)?
        .frames
        .as_ref()
        .map(|frames| frames.keys().cloned().collect()))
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
    use scene_logic::atlas::{AtlasTexture, plist_texture};
    let atlas = parsed_atlas(root, source.relative())?;
    let frames = atlas
        .frames
        .as_ref()
        .ok_or_else(|| format!("{}: particle plist has no sprite frames", source.relative()))?;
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
            cached_image(root, source.relative(), || decode(root, &bytes))?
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
    let frame = frames
        .get(sprite)
        .ok_or("Missing atlas sprite")?
        .bind(texture_size)
        .map_err(|e| format!("{e:?}"))?;
    let plan = frame
        .restore(texture_size, UvRect::FULL)
        .map_err(|e| format!("{e:?}"))?;
    let copy = plan.copy.ok_or("Empty atlas sprite")?;
    let cropped = crop_pixels(&image, copy.packed.origin(), copy.packed.size());
    let (_, rgba) = invoke(&json!({"root":root,"operation":"atlas","dimensions":plan.output,"source":copy.packed.size(),"origin":copy.origin,"turns":copy.rotation.upright_quarter_turns()}),cropped.as_slice()).map_err(|e| e.to_string())?;
    Ok(Pixels::new(plan.output, rgba))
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

pub fn resolve_visual(
    root: &Path,
    kind: Kind,
    value: &Value,
    texture: u32,
) -> Result<Option<AssetImage>, String> {
    if kind == Kind::Window {
        let binding = scene_logic::document::WindowBinding::parse(value, PathUse::Runtime, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let pixels = file_image(root, binding.path.relative())?;
        let size =
            TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("Invalid window texture")?;
        let geometry = binding
            .geometry(size, LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        let mut sources = Vec::new();
        let mut data = Vec::new();
        let mut patches = Vec::new();
        for patch in geometry.patches {
            let crop = patch.uv.pixels(size).ok_or("Invalid window crop")?;
            let mut rgba = crop_pixels(&pixels, crop.origin(), crop.size());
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
        let (_,rgba)=invoke(&json!({"root":root,"operation":"raster","dimensions":geometry.size,"sources":sources,"patches":patches}),data.as_slice()).map_err(|e|e.to_string())?;
        return Ok(Some(full_image(Pixels::new(geometry.size, rgba), texture)));
    }
    if kind == Kind::Button {
        let appearance = scene_logic::document::button_appearance(value, PathUse::Runtime)
            .map_err(|e| format!("{e:?}"))?;
        return button_image(root, appearance.idle, texture).map(Some);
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
        centered(
            uv.pixels(size)
                .ok_or("Empty UV crop")?
                .size()
                .map(f64::from),
        )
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
    let destination = format!("out/scene/{}.json", scene.scene);
    if original != destination {
        validate_overlay_rename(root, original)?;
    }
    let overlays = scene_logic::document::resolve_overlays(scene, |name| {
        let file = format!("out/scene/{}.json", name.as_str());
        if original != destination && file == original {
            return Err(format!(
                "{file}: overlay references the Scene being renamed"
            ));
        }
        let raw = read::read_at(root, &file, read::MAX_READ)
            .map_err(|error| format!("{file}: {error}"))?;
        crate::parse_scene(&raw, Some(name.as_str()))
    })
    .map_err(|error| error.to_string())?;
    for overlay in &overlays {
        validate_resources(root, overlay).map_err(|error| format!("{}: {error}", overlay.scene))?;
    }
    validate_resources(root, scene)
}

fn validate_overlay_rename(root: &Path, original: &str) -> Result<(), String> {
    let Some(name) = original
        .strip_prefix("out/scene/")
        .and_then(|path| path.strip_suffix(".json"))
    else {
        return Ok(());
    };
    for file in crate::Editor::Scene.files(root)? {
        if file == original {
            continue;
        }
        let raw = read::read_at(root, &file, read::MAX_READ)
            .map_err(|error| format!("{file}: {error}"))?;
        let value = tools_core::json::parse(&raw, read::MAX_READ)
            .map_err(|error| format!("{file}: {error}"))?;
        if value["overlays"].as_array().is_some_and(|overlays| {
            overlays
                .iter()
                .any(|reference| reference.as_str() == Some(name))
        }) {
            return Err(format!(
                "{} -> {name}: rename would leave an unresolved overlay Scene",
                value["scene"].as_str().unwrap_or(&file)
            ));
        }
    }
    Ok(())
}

fn validate_resources(root: &Path, scene: &SceneDocument) -> Result<(), String> {
    scene.validate_formal_fields()?;
    let prepared = scene.prepare(LIMITS).map_err(|e| format!("{e:?}"))?;
    let dependencies = scene_logic::document::asset_dependencies(&prepared.layout)
        .map_err(|e| format!("{e:?}"))?;
    for (reference, node) in &prepared.layout.nodes {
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
    let mut request = json!({"root":root,"operation":"font","text":label.text(),"font_size":label.font_size(),"face":label.font().face(),"spacing":label.line_spacing()});
    let (meta, _) = invoke(&request, raw.as_slice()).map_err(|e| e.to_string())?;
    let bounds = serde_json::from_value(meta["bounds"].clone()).map_err(|e| e.to_string())?;
    let raster =
        scene_logic::text::Raster::from_measured_bounds(bounds).map_err(|e| format!("{e:?}"))?;
    request["dimensions"] = json!(raster.size);
    request["origin"] = json!(raster.draw_origin);
    request["color"] = json!(label.rgba());
    let (_, rgba) = invoke(&request, raw.as_slice()).map_err(|e| e.to_string())?;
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
    let bounds = centered(
        uv.pixels(size)
            .ok_or("Empty button UV")?
            .size()
            .map(f64::from),
    );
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
            Kind::Window => "window",
            Kind::Animation => "animation",
            _ => return None,
        };
        return parent
            .get_mut("events")?
            .as_array_mut()?
            .iter_mut()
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
    let files = crate::Editor::Scene.files(root)?;
    let mut names: std::collections::BTreeSet<_> = files
        .iter()
        .filter(|file| file.as_str() != original)
        .filter_map(|file| file.strip_prefix("out/scene/")?.strip_suffix(".json"))
        .collect();
    names.insert(name);
    let entries = names
        .into_iter()
        .filter_map(scene_logic::transition::SceneName::new);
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
