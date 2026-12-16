use scene_logic::uv::{PixelRect, TextureSize, UvRect};
use serde_json::Value;

pub fn read_rect(value: &Value) -> Option<UvRect> {
    let coords = value.as_array().filter(|coords| coords.len() == 4)?;
    let mut edges = [0.0; 4];
    for (edge, value) in edges.iter_mut().zip(coords) {
        // Adapter decimals preserve the original f64 before pixel rounding.
        *edge = value.as_f64().or_else(|| value.as_str()?.parse().ok())?;
    }
    UvRect::new(edges)
}

pub fn convert(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let number = |number: Option<u64>| number.and_then(|n| u32::try_from(n).ok());
    let texture = TextureSize::new(
        number(request["size"][0].as_u64()).ok_or("TextureSize")?,
        number(request["size"][1].as_u64()).ok_or("TextureSize")?,
    )
    .ok_or("TextureSize")?;
    let mut rectangle = [0; 4];
    if request["mode"] == "from_pixels" {
        for (index, value) in rectangle.iter_mut().enumerate() {
            *value = number(request["values"][index].as_u64()).ok_or("PixelRect")?;
        }
        let [x, y, width, height] = rectangle;
        let uv = PixelRect::new([x, y], [width, height], texture)
            .and_then(|rect| rect.authored_uv(texture))
            .ok_or("PixelRect")?;
        return Ok(format!("{:?}", uv.edges()));
    }
    if request["mode"] != "from_uv" {
        return Err("Unknown UV mode".into());
    }
    let uv = read_rect(&request["values"]).ok_or("UvRect")?;
    let rect = uv.pixels(texture).ok_or("PixelRect")?;
    let [x, y] = rect.origin();
    let [width, height] = rect.size();
    Ok(format!("{:?}", [x, y, width, height]))
}
