use scene_logic::atlas::{Frame, Rotation, Trim};
use scene_logic::uv::{PixelRect, TextureSize, UvRect};

pub fn restore(input: &str) -> Result<String, String> {
    let frame = scene_logic::json::parse_value(input)?;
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
    Ok(format!("[{:?},{crop:?},{:?}]", plan.output, copy.origin))
}
