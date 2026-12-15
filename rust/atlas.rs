use scene_logic::asset::{AssetPath, PathUse, TextureStorage};
use scene_logic::atlas::{
    AtlasError, AtlasTexture, Frame, Rotation, Trim, frame_geometry, plist_texture, select_texture,
};
use scene_logic::plist::Value as Plist;
use scene_logic::uv::{PixelRect, TextureSize, UvRect};
use std::collections::BTreeMap;
use std::path::Path;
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
            fields.insert("name".into(), Rc::new(Plist::String("frame".into())));
            match frame_geometry(&Plist::Object(fields)) {
                Ok(frames) => {
                    let frame = frames["frame"];
                    let [x, y] = frame.packed_origin();
                    let [sw, sh] = frame.packed_size();
                    let rotated = frame.rotation() == Rotation::Clockwise;
                    let [tw, th] = if rotated { [sh, sw] } else { [sw, sh] };
                    let [width, height] = frame.original().extent().map(|value| value as u32);
                    let [ox, oy] = frame.trim_origin();
                    serde_json::json!({"frame":[x,y,tw,th,width,height,ox,oy,rotated]})
                }
                Err(_) => serde_json::json!({"error":"Invalid atlas frame geometry"}),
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
    for tier in texture_tiers(&request)? {
        let matches: Vec<_> = tier
            .iter()
            .filter_map(|candidate| {
                let path = root.join(candidate).canonicalize().ok()?;
                let relative = path.strip_prefix(&root).ok()?;
                if !path.is_file() {
                    return None;
                }
                relative.to_str().map(str::to_owned)
            })
            .collect();
        match select_texture(matches.iter().map(String::as_str)) {
            Ok(path) => return Ok(serde_json::json!({"path":path}).to_string()),
            Err(AtlasError::TextureMissing) => {}
            Err(AtlasError::TextureAmbiguous) => {
                return Ok(serde_json::json!({"ambiguous":true}).to_string());
            }
            Err(error) => return Err(format!("{error:?}")),
        }
    }
    Ok("{}".into())
}

fn texture_tiers(request: &serde_json::Value) -> Result<Vec<Vec<String>>, String> {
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
                request["metadata"][key]
                    .as_str()
                    .filter(|filename| !filename.is_empty())
                    .map(|name| (key.to_owned(), Rc::new(Plist::String(name.to_owned()))))
            })
            .collect(),
    );
    let document = Plist::Object(BTreeMap::from([("metadata".to_owned(), Rc::new(metadata))]));
    let mut tiers = external_tiers(&document, path, None)?;
    let pages = request["pages"]
        .as_array()
        .ok_or("Invalid atlas page names")?;
    let empty = Plist::Object(BTreeMap::new());
    let page_candidates = pages
        .iter()
        .map(|page| {
            let name = page.as_str().ok_or("Invalid atlas page name")?;
            external_tiers(&empty, path, Some(name))?
                .into_iter()
                .next()
                .and_then(|tier| tier.into_iter().next())
                .ok_or_else(|| "Invalid atlas page name".to_owned())
        })
        .collect::<Result<Vec<_>, String>>()?;
    if !page_candidates.is_empty() {
        tiers.push(page_candidates);
    }
    Ok(tiers)
}

fn external_tiers(
    document: &Plist,
    path: AssetPath<'_>,
    explicit: Option<&str>,
) -> Result<Vec<Vec<String>>, String> {
    let AtlasTexture::External(candidates) = plist_texture(
        document,
        path,
        Some(TextureStorage::External),
        explicit,
        None,
    )
    .map_err(|error| format!("Invalid external atlas texture: {error:?}"))?
    else {
        return Err("Invalid external atlas texture".into());
    };
    candidates
        .tiers()
        .iter()
        .map(|tier| {
            tier.iter()
                .map(|file| {
                    file.strip_prefix("./assets/")
                        .map(str::to_owned)
                        .ok_or_else(|| "Invalid external atlas path".to_owned())
                })
                .collect()
        })
        .collect()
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

type Restoration = ([u32; 2], [u32; 4], [u32; 2]);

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
    Ok((plan.output, crop, copy.origin))
}
