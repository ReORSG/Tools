use scene_logic::text::{MAX_SCENE_LABELS, Raster};

pub fn validate_labels(input: &str) -> Result<String, String> {
    let labels: Vec<serde_json::Value> = scene_logic::json::parse(input)?;
    if labels.len() > MAX_SCENE_LABELS {
        return Err("Invalid text validation batch".to_owned());
    }
    let results: Vec<_> = labels
        .iter()
        .map(|value| {
            use super::text_label::{error_code, label};
            if !value.is_object() {
                return serde_json::json!({"code": 1});
            }
            match label(value) {
                Ok(label) => serde_json::json!({
                    "code": 0, "spacing": label.line_spacing(), "rgba": label.rgba(),
                    "font_path": format!("assets/{}", label.font().relative()),
                    "font_face": label.font().face(),
                }),
                Err(error) => serde_json::json!({"code": error_code(error)}),
            }
        })
        .collect();
    serde_json::to_string(&results).map_err(|error| error.to_string())
}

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
