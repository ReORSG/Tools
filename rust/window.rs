use crate::window_raster::RasterPatch;
use scene_logic::uv::{TextureSize, UvRect};
use scene_logic::window::{Fill, OutputLimits, SliceMode, Window};

pub fn conversion_defaults(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let axis = |index: usize| {
        request["texture"][index]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("Invalid texture size")
    };
    let texture = TextureSize::new(axis(0)?, axis(1)?).ok_or("Invalid texture size")?;
    let window = window_conversion_defaults(&request["entry"], texture)
        .map_err(|error| format!("{error:?}"))?;
    let [width, height] = window.size;
    let [[left, right], [top, bottom]] = window.edges;
    let mode = match window.mode {
        SliceMode::Nine => "nine",
        SliceMode::Horizontal => "horizontal",
        SliceMode::Vertical => "vertical",
    };
    Ok(format!(
        "{{\"size\":{{\"width\":{width},\"height\":{height}}},\"slice\":{{\"left\":{left},\"right\":{right},\"top\":{top},\"bottom\":{bottom}}},\"slice_mode\":\"{mode}\"}}"
    ))
}

pub fn geometry(input: &str) -> Result<String, String> {
    let input = scene_logic::json::parse_value(input)?;
    let integer = |value: Option<u64>| {
        value
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("InvalidBase")
    };
    let window_pixel = |value: &serde_json::Value| {
        value
            .as_f64()
            .filter(|value| (0.0..=f64::from(u32::MAX)).contains(value) && value.fract() == 0.0)
            .map(|value| value as u32)
            .ok_or("InvalidWindowPixels")
    };
    let texture = TextureSize::new(
        integer(input["source"][0].as_u64())?,
        integer(input["source"][1].as_u64())?,
    )
    .ok_or("InvalidCrop")?;
    let uv = if input["uv"].is_null() {
        UvRect::FULL
    } else {
        let coords = input["uv"]
            .as_array()
            .filter(|coords| coords.len() == 4)
            .ok_or("InvalidCrop")?;
        let axis = |index: usize| coords[index].as_f64().ok_or("InvalidCrop");
        UvRect::new([axis(0)?, axis(1)?, axis(2)?, axis(3)?]).ok_or("InvalidCrop")?
    };
    let mode = match input["mode"].as_str() {
        Some("nine") => SliceMode::Nine,
        Some("horizontal") => SliceMode::Horizontal,
        Some("vertical") => SliceMode::Vertical,
        _ => return Err("InvalidMode".into()),
    };
    let fill = match input["fill"].as_str() {
        Some("repeat") => Fill::Repeat,
        Some("stretch") => Fill::Stretch,
        _ => return Err("InvalidFill".into()),
    };
    let window = Window {
        size: [
            window_pixel(&input["size"][0])?,
            window_pixel(&input["size"][1])?,
        ],
        scale: [
            input["scale"][0].as_f64().ok_or("InvalidScale")?,
            input["scale"][1].as_f64().ok_or("InvalidScale")?,
        ],
        edges: [
            [
                window_pixel(&input["edges"][0])?,
                window_pixel(&input["edges"][1])?,
            ],
            [
                window_pixel(&input["edges"][2])?,
                window_pixel(&input["edges"][3])?,
            ],
        ],
        mode,
        fill,
    };
    let limits = OutputLimits {
        max_side: integer(input["max_side"].as_u64())?,
        max_pixels: input["max_pixels"].as_u64().ok_or("InvalidBase")?,
    };
    let plan = window
        .geometry(texture, uv, limits)
        .map_err(|error| format!("{error:?}"))?;
    let mut patches = Vec::with_capacity(plan.patches.len());
    for patch in plan.patches {
        let patch = RasterPatch::from_plan(patch, texture).ok_or("InvalidCrop")?;
        let [x, y] = patch.crop.origin();
        let [w, h] = patch.crop.size();
        // Pillow crops use half-open edges: far = origin + extent.
        let bounds = [x, y, x + w, y + h];
        patches.push(format!(
            "[{:?},{:?},{bounds:?},{},{}]",
            patch.origin, patch.size, patch.repeat[0], patch.repeat[1]
        ));
    }
    Ok(format!("[{:?},[{}]]", plan.size, patches.join(",")))
}
use scene_logic::document::window_conversion_defaults;
