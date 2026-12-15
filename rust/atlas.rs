use scene_logic::asset::{AssetPath, PathUse, TextureStorage};
use scene_logic::atlas::{AtlasTexture, Frame, Rotation, Trim, plist_texture};
use scene_logic::plist::Value as Plist;
use scene_logic::uv::{PixelRect, TextureSize, UvRect};
use std::collections::BTreeMap;
use std::rc::Rc;

pub fn texture_candidates(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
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
    serde_json::to_string(&tiers).map_err(|error| error.to_string())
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
