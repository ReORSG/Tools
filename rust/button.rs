use scene_logic::asset::{PathError, PathUse};
use scene_logic::button::{ButtonGeometry, ButtonVisual, Edges, Part, TextureRole};
use scene_logic::document::{VisualError, button_appearance, visual_sources};
use scene_logic::edit::Kind;
use scene_logic::uv::{TextureSize, UvRect};
use serde_json::Value;

pub fn state_key(input: &str) -> Result<String, String> {
    let (active, scale): (bool, Option<f64>) = scene_logic::json::parse(input)?;
    let key = match ButtonVisual::select(active, scale) {
        ButtonVisual::PressedImage => "on push",
        ButtonVisual::Idle | ButtonVisual::ScaledIdle(_) => "idle",
    };
    serde_json::to_string(key).map_err(|error| error.to_string())
}

pub fn appearance_issues(input: &str) -> Result<String, String> {
    collect_appearance_issues(input, |record| {
        button_appearance(record, PathUse::Authoring).err()
    })
}

pub fn toggle_appearance_issues(input: &str) -> Result<String, String> {
    collect_appearance_issues(input, |record| {
        visual_sources(Kind::Toggle, record, PathUse::Authoring).err()
    })
}

fn collect_appearance_issues(
    input: &str,
    inspect: impl Fn(&Value) -> Option<VisualError>,
) -> Result<String, String> {
    let records: Vec<(String, Value)> = scene_logic::json::parse(input)?;
    let issues: Vec<_> = records
        .iter()
        .filter_map(|(reference, record)| {
            inspect(record)
                // The authoring migration path still needs to accept generated inputs.
                .filter(|error| !matches!(error, VisualError::Path(PathError::Generated)))
                .map(|error| (reference, format!("{error:?}")))
        })
        .collect();
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}

pub fn geometry(input: &str) -> Result<String, String> {
    let input = scene_logic::json::parse_value(input)?;
    let dimension = |value: Option<u64>| value.and_then(|v| u32::try_from(v).ok());
    let part = |key: &str, index: usize| {
        let dims = input[key].as_array().filter(|dims| dims.len() == 2)?;
        let uv = &input["uvs"][index];
        let uv = if uv.is_null() {
            UvRect::FULL
        } else {
            let coords = uv.as_array().filter(|coords| coords.len() == 4)?;
            UvRect::new([
                coords[0].as_f64()?,
                coords[1].as_f64()?,
                coords[2].as_f64()?,
                coords[3].as_f64()?,
            ])?
        };
        Some(Part {
            texture: TextureSize::new(dimension(dims[0].as_u64())?, dimension(dims[1].as_u64())?)?,
            uv,
        })
    };
    let edge = part("edge", 0).ok_or("Crop")?;
    let repeat = part("repeat", 1).ok_or("Crop")?;
    let right = part("right_texture", 2);
    let edges = match input["mode"].as_str() {
        Some("left") => Edges::Left,
        Some("right") => Edges::Right,
        Some("both") => Edges::Both {
            left: dimension(input["left"].as_u64()).ok_or("Edges")?,
            right: dimension(input["right"].as_u64()).ok_or("Edges")?,
        },
        Some("separate") => Edges::Separate {
            right: right.ok_or("MissingRight")?,
        },
        _ => return Err("Edges".into()),
    };
    let width = dimension(input["width"].as_u64()).ok_or("SizeLimit")?;
    let geometry = ButtonGeometry::compose(width, edge, repeat, edges)
        .map_err(|error| format!("{error:?}"))?;
    let mut patches = Vec::with_capacity(geometry.patches.len());
    for patch in geometry.patches {
        let (role, part) = match patch.texture {
            TextureRole::Edge => (0, edge),
            TextureRole::Repeat => (1, repeat),
            TextureRole::Right => (2, right.ok_or("MissingRight")?),
        };
        let crop = patch.uv.pixels(part.texture).ok_or("Crop")?;
        let [x, y] = crop.origin();
        let [w, h] = crop.size();
        let bounds = [x, y, x + w, y + h];
        patches.push(format!(
            "[{role},{},{},{bounds:?},{}]",
            patch.x, patch.width, patch.flip_x
        ));
    }
    Ok(format!("[{}]", patches.join(",")))
}
