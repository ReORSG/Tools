pub(crate) const BATCH_FRAMES: u32 = 12;

pub fn tile_crop(index: u32, columns: u32, width: u32, height: u32) -> Option<[u32; 4]> {
    if columns == 0 || width == 0 || height == 0 {
        return None;
    }
    // Tile origin = column index × tile width, row index × tile height.
    let x = (index % columns).checked_mul(width)?;
    let y = (index / columns).checked_mul(height)?;
    x.checked_add(width)?;
    y.checked_add(height)?;
    Some([x, y, width, height])
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{BATCH_FRAMES, tile_crop};
    use serde_json::{Value, json};

    const MAX_SIDE: u32 = 8192;
    const MAX_PIXELS: u32 = 16_777_216;
    const MAX_COLUMNS: u32 = 4;

    pub fn plan(input: &str) -> Result<String, String> {
        let input: Value = scene_logic::json::parse(input)?;
        let number = |key: &str| {
            input[key]
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .ok_or("Invalid sheet parameter")
        };
        let (width, height, start, count) = (
            number("width")?,
            number("height")?,
            number("start")?,
            number("count")?,
        );
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err("アニメーションの実寸画像がシート上限を超えています。".into());
        }
        let pixels = width * height;
        if pixels > MAX_PIXELS {
            return Err("アニメーションの実寸画像がシート画素数の上限を超えています。".into());
        }
        if !(1..=BATCH_FRAMES).contains(&count) || start.checked_add(count).is_none() {
            return Err("Invalid sheet frame range".into());
        }
        let mut pages = Vec::new();
        let mut remaining = count;
        while remaining > 0 {
            let columns = MAX_COLUMNS
                .min(remaining)
                .min(MAX_SIDE / width)
                .min(MAX_PIXELS / pixels);
            // Page capacity = columns × whole rows allowed by both side and padded pixel budgets.
            let rows = (MAX_SIDE / height).min(MAX_PIXELS / (pixels * columns));
            let frames = remaining.min(columns * rows);
            let columns = columns.min(frames);
            let rows = frames.div_ceil(columns);
            let offsets: Vec<_> = (0..frames)
                .map(|index| {
                    let [x, y, _, _] =
                        tile_crop(index, columns, width, height).expect("bounded sheet tile");
                    [x, y]
                })
                .collect();
            pages.push(
                json!({"start":start + count - remaining,"count":frames,"columns":columns,
                "size":[width * columns,height * rows],"offsets":offsets}),
            );
            remaining -= frames;
        }
        serde_json::to_string(&pages).map_err(|error| error.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::plan;
