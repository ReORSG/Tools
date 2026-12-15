use scene_logic::button::{ButtonGeometry, Edges, Part, TextureRole};
use scene_logic::uv::{TextureSize, UvRect};

pub fn geometry(input: &str) -> Result<String, String> {
    let input = scene_logic::json::parse_value(input)?;
    let dimension = |value: Option<u64>| value.and_then(|v| u32::try_from(v).ok());
    let part = |key: &str| {
        let dims = input[key].as_array().filter(|dims| dims.len() == 2)?;
        Some(Part {
            texture: TextureSize::new(dimension(dims[0].as_u64())?, dimension(dims[1].as_u64())?)?,
            uv: UvRect::FULL,
        })
    };
    let edge = part("edge").ok_or("Crop")?;
    let repeat = part("repeat").ok_or("Crop")?;
    let right = part("right_texture");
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
