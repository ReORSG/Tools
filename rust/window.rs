use scene_logic::uv::{TextureSize, UvRect};
use scene_logic::window::{Fill, OutputLimits, SliceMode, Window};

pub fn geometry(input: &str) -> Result<String, String> {
    let input = scene_logic::json::parse_value(input)?;
    let integer = |value: Option<u64>| {
        value
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("InvalidBase")
    };
    let texture = TextureSize::new(
        integer(input["source"][0].as_u64())?,
        integer(input["source"][1].as_u64())?,
    )
    .ok_or("InvalidCrop")?;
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
            integer(input["size"][0].as_u64())?,
            integer(input["size"][1].as_u64())?,
        ],
        scale: [
            input["scale"][0].as_f64().ok_or("InvalidScale")?,
            input["scale"][1].as_f64().ok_or("InvalidScale")?,
        ],
        edges: [
            [
                integer(input["edges"][0].as_u64())?,
                integer(input["edges"][1].as_u64())?,
            ],
            [
                integer(input["edges"][2].as_u64())?,
                integer(input["edges"][3].as_u64())?,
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
        .geometry(texture, UvRect::FULL, limits)
        .map_err(|error| format!("{error:?}"))?;
    let mut patches = Vec::with_capacity(plan.patches.len());
    for patch in plan.patches {
        let crop = patch.uv.pixels(texture).ok_or("InvalidCrop")?;
        let [x, y] = crop.origin();
        let [w, h] = crop.size();
        let bounds = [x, y, x + w, y + h];
        patches.push(format!(
            "[{:?},{:?},{bounds:?},{},{}]",
            patch.origin,
            patch.size,
            patch.repetitions[0] != 1.0,
            patch.repetitions[1] != 1.0
        ));
    }
    Ok(format!("[{:?},[{}]]", plan.size, patches.join(",")))
}
