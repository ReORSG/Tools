use scene_logic::asset::{AssetPath, PathUse, TextureStorage};
use scene_logic::atlas::{
    AtlasError, AtlasTexture, ExternalTextures, Frame, FrameGeometry, Rotation, TextureError, Trim,
    plist_texture,
};
use scene_logic::plist::Value as Plist;
use scene_logic::uv::{PixelRect, TextureSize, UvRect};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub fn frame_geometry_batch(input: &str) -> Result<String, String> {
    let frames: Vec<serde_json::Value> = scene_logic::json::parse(input)?;
    let results: Vec<_> = frames
        .iter()
        .map(|frame| {
            let mut fields = BTreeMap::new();
            for key in [
                "frame",
                "spriteSize",
                "sourceSize",
                "spriteColorRect",
                "cornerOffset",
                "offset",
            ] {
                if let Some(values) = frame[key].as_array() {
                    let values = values
                        .iter()
                        .map(|value| value.as_f64().map(|number| Rc::new(Plist::Real(number))))
                        .collect::<Option<Vec<_>>>();
                    let Some(values) = values else {
                        return serde_json::json!({"error":"Invalid atlas frame geometry"});
                    };
                    fields.insert(key.to_owned(), Rc::new(Plist::Array(values)));
                }
            }
            fields.insert(
                "rotated".into(),
                Rc::new(Plist::Boolean(frame["rotated"] == true)),
            );
            match FrameGeometry::from_plist_record(&Plist::Object(fields)) {
                Some(frame) => {
                    let [x, y] = frame.packed_origin();
                    let [sw, sh] = frame.packed_size();
                    let rotated = frame.rotation() == Rotation::Clockwise;
                    let [tw, th] = if rotated { [sh, sw] } else { [sw, sh] };
                    let [width, height] = frame.original().extent().map(|value| value as u32);
                    let [ox, oy] = frame.trim_origin();
                    serde_json::json!({"frame":[x,y,tw,th,width,height,ox,oy,rotated]})
                }
                None => serde_json::json!({"error":"Invalid atlas frame geometry"}),
            }
        })
        .collect();
    serde_json::to_string(&results).map_err(|error| error.to_string())
}

pub fn texture_candidates(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    serde_json::to_string(&texture_tiers(&request)?).map_err(|error| error.to_string())
}

pub fn resolve_texture(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let root = request["root"].as_str().ok_or("Invalid atlas directory")?;
    let root = Path::new(root)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let candidates = external_textures(&request)?;
    let mut directories = RuntimeTextureDirectories::default();
    match candidates.select(|candidate| {
        if request["runtime"] == true {
            return directories.matches(&root, candidate).unwrap_or_default();
        }
        candidate
            .strip_prefix("./assets/")
            .and_then(|candidate| canonical_texture(&root, candidate))
            .into_iter()
            .collect()
    }) {
        Ok(path) => Ok(serde_json::json!({"path":path}).to_string()),
        Err(TextureError::Lookup(AtlasError::TextureMissing)) => Ok("{}".into()),
        Err(TextureError::Lookup(AtlasError::TextureAmbiguous)) => {
            Ok(serde_json::json!({"ambiguous":true}).to_string())
        }
        Err(error) => Err(format!("{error:?}")),
    }
}

fn canonical_texture(root: &Path, candidate: &str) -> Option<String> {
    let path = root.join(candidate).canonicalize().ok()?;
    let relative = path.strip_prefix(root).ok()?;
    path.is_file().then_some(relative.to_str()?.to_owned())
}

pub(crate) fn runtime_texture_matches(root: &Path, candidate: &str) -> Option<Vec<String>> {
    RuntimeTextureDirectories::default().matches(root, candidate)
}

type Filenames = BTreeMap<String, Vec<String>>;

#[derive(Default)]
struct RuntimeTextureDirectories(BTreeMap<PathBuf, Option<Filenames>>);

impl RuntimeTextureDirectories {
    fn matches(&mut self, root: &Path, candidate: &str) -> Option<Vec<String>> {
        let asset = AssetPath::new(candidate, PathUse::Runtime).ok()?;
        if !asset.runtime_dictionary() {
            return None;
        }
        let relative = Path::new(asset.relative());
        let filename = relative.file_name()?.to_str()?.to_ascii_lowercase();
        let folder = relative.parent()?;
        let filenames = self
            .0
            .entry(folder.to_owned())
            .or_insert_with(|| index_texture_directory(root, folder));
        filenames.as_ref()?.get(&filename).cloned()
    }
}

fn index_texture_directory(root: &Path, folder: &Path) -> Option<Filenames> {
    let directory = root.join(folder).canonicalize().ok()?;
    if directory.strip_prefix(root).ok()? != folder {
        return None;
    }
    let mut filenames = Filenames::new();
    for entry in directory.read_dir().ok()?.filter_map(Result::ok) {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let name = entry.file_name();
        if let Some(name) = name.to_str()
            && let Some(relative) = folder.join(name).to_str()
        {
            filenames
                .entry(name.to_ascii_lowercase())
                .or_default()
                .push(relative.to_owned());
        }
    }
    Some(filenames)
}

pub fn resolve_scene_material_paths(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let root = Path::new(
        request["root"]
            .as_str()
            .ok_or("Invalid Scene assets directory")?,
    )
    .canonicalize()
    .map_err(|error| error.to_string())?;
    let paths = request["paths"]
        .as_array()
        .ok_or("Invalid Scene material paths")?;
    let mut directories = RuntimeTextureDirectories::default();
    let results = paths
        .iter()
        .map(|path| {
            let Some(relative) = path.as_str() else {
                return serde_json::json!({"error": "Invalid Scene material path"});
            };
            let candidate = format!("./assets/{relative}");
            let Ok(authored) = AssetPath::new(&candidate, PathUse::Authoring) else {
                return serde_json::json!({"error": "Invalid Scene material path"});
            };
            if !authored.runtime_dictionary() {
                return serde_json::json!({"unsupported": true});
            }
            if AssetPath::new(&candidate, PathUse::Runtime).is_err() {
                return serde_json::json!({"error": "Reserved Scene material path", "authoring_only": true});
            }
            let matches = directories.matches(&root, &candidate).unwrap_or_default();
            match matches.as_slice() {
                [] => serde_json::json!({"error": "Scene material file missing"}),
                [path] => serde_json::json!({"path": path.replace('\\', "/")}),
                _ => serde_json::json!({"error": "Ambiguous Scene material filename"}),
            }
        })
        .collect::<Vec<_>>();
    Ok(serde_json::json!(results).to_string())
}

fn texture_tiers(request: &serde_json::Value) -> Result<Vec<Vec<String>>, String> {
    let candidates = external_textures(request)?;
    let tiers = if request["runtime"] == true {
        candidates.runtime_tiers()
    } else {
        candidates
            .tiers()
            .iter()
            .map(|tier| tier.iter().map(String::as_str).collect())
            .collect()
    };
    tiers
        .into_iter()
        .map(|tier| {
            tier.into_iter()
                .map(|file| {
                    file.strip_prefix("./assets/")
                        .map(str::to_owned)
                        .ok_or_else(|| "Invalid external atlas path".to_owned())
                })
                .collect()
        })
        .collect()
}

fn external_textures(request: &serde_json::Value) -> Result<ExternalTextures, String> {
    let filename = request["filename"]
        .as_str()
        .ok_or("Invalid atlas filename")?;
    let logical = format!("./assets/{filename}");
    let path =
        AssetPath::new(&logical, PathUse::Authoring).map_err(|_| "Invalid atlas filename")?;
    let metadata = Plist::Object(
        ["realTextureFileName", "textureFileName"]
            .into_iter()
            .filter_map(|key| {
                let value = request["metadata"].get(key)?;
                let field = match value.as_str() {
                    Some(name) if !name.is_empty() || request["runtime"] == true => {
                        Plist::String(name.to_owned())
                    }
                    None if request["runtime"] == true => Plist::Null,
                    _ => return None,
                };
                Some((key.to_owned(), Rc::new(field)))
            })
            .collect(),
    );
    let document = Plist::Object(BTreeMap::from([("metadata".to_owned(), Rc::new(metadata))]));
    let AtlasTexture::External(candidates) =
        plist_texture(&document, path, Some(TextureStorage::External), None, None)
            .map_err(|error| format!("Invalid external atlas texture: {error:?}"))?
    else {
        return Err("Invalid external atlas texture".into());
    };
    let pages = request["pages"]
        .as_array()
        .ok_or("Invalid atlas page names")?
        .iter()
        .map(|page| page.as_str().ok_or("Invalid atlas page name"))
        .collect::<Result<Vec<_>, _>>()?;
    candidates
        .with_page_names(path, pages)
        .map_err(|error| format!("Invalid external atlas texture: {error:?}"))
}

pub fn restore(input: &str) -> Result<String, String> {
    let frame = scene_logic::json::parse_value(input)?;
    serde_json::to_string(&restore_plan(&frame)?).map_err(|error| error.to_string())
}

pub fn restore_batch(input: &str) -> Result<String, String> {
    let frames: Vec<serde_json::Value> = scene_logic::json::parse(input)?;
    let plans: Vec<_> = frames
        .iter()
        .map(|frame| match restore_plan(frame) {
            Ok(plan) => serde_json::json!({"plan": plan}),
            Err(error) => serde_json::json!({"error": error}),
        })
        .collect();
    serde_json::to_string(&plans).map_err(|error| error.to_string())
}

type Restoration = ([u32; 2], [u32; 4], [u32; 2], i8);

fn restore_plan(frame: &serde_json::Value) -> Result<Restoration, String> {
    let pair = |key: &str| {
        let array = frame[key].as_array().filter(|pair| pair.len() == 2)?;
        let integer = |axis: usize| u32::try_from(array[axis].as_u64()?).ok();
        Some([integer(0)?, integer(1)?])
    };
    let dimensions = |key| {
        let [width, height] = pair(key)?;
        TextureSize::new(width, height)
    };
    let texture = dimensions("texture").ok_or("Invalid atlas texture size")?;
    let original = dimensions("original").ok_or("Invalid atlas frame size")?;
    let packed = PixelRect::new(
        pair("packed_origin").ok_or("Invalid packed atlas origin")?,
        pair("packed_size").ok_or("Invalid packed atlas size")?,
        texture,
    )
    .ok_or("Invalid packed atlas bounds")?;
    let rotation = match frame["rotation"].as_str() {
        Some("none") => Rotation::None,
        Some("cw") => Rotation::Clockwise,
        Some("ccw") => Rotation::Counterclockwise,
        _ => return Err("Invalid atlas rotation".into()),
    };
    let trim = Trim::TopLeft(pair("trim").ok_or("Invalid atlas trim")?);
    let plan = Frame {
        packed,
        rotation,
        original,
        trim,
    }
    .restore(texture, UvRect::FULL)
    .map_err(|error| format!("{error:?}"))?;
    let copy = plan.copy.ok_or("Empty atlas frame")?;
    let [x, y] = copy.packed.origin();
    let [width, height] = copy.packed.size();
    let crop = [x, y, x + width, y + height];
    Ok((
        plan.output,
        crop,
        copy.origin,
        copy.rotation.upright_quarter_turns(),
    ))
}
