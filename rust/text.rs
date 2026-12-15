use scene_logic::text::{MAX_SCENE_LABELS, Raster};

pub fn raster_bounds(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let bounds = request
        .as_array()
        .filter(|bounds| bounds.len() <= MAX_SCENE_LABELS)
        .ok_or("Invalid text bounds batch")?;
    let results = bounds
        .iter()
        .map(|value| {
            let coords = value.as_array().filter(|coords| coords.len() == 4)?;
            let bounds = [
                coords[0].as_f64()?,
                coords[1].as_f64()?,
                coords[2].as_f64()?,
                coords[3].as_f64()?,
            ];
            Raster::from_measured_bounds(bounds).ok()
        })
        .map(|raster| {
            raster.map_or_else(
                || "null".to_owned(),
                |raster| format!("[{:?},{:?}]", raster.size, raster.draw_origin),
            )
        })
        .collect::<Vec<_>>();
    Ok(format!("[{}]", results.join(",")))
}
