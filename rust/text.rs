use scene_logic::document::attached_text;
use scene_logic::text::{Label, MAX_FONT_BYTES, MAX_SCENE_LABELS, Raster};

fn label_style(label: Label<'_>) -> serde_json::Value {
    serde_json::json!({
        "code": 0, "spacing": label.line_spacing(), "rgba": label.rgba(),
        "font_path": format!("assets/{}", label.font().relative()),
        "font_face": label.font().face(),
        "font_max_bytes": MAX_FONT_BYTES,
    })
}

pub fn document_labels(input: &str) -> Result<String, String> {
    let raw = scene_logic::json::parse_value(input)?;
    let Some(scene) = super::edit::editable_scene(&raw) else {
        return Ok("null".into());
    };
    let Ok(layout) = scene.layout() else {
        return Ok("null".into());
    };
    let labels = match attached_text(&layout) {
        Ok(labels) => labels,
        Err(error) => return Ok(serde_json::json!({"error": format!("{error:?}")}).to_string()),
    };
    let entries = labels
        .into_iter()
        .flat_map(|(owner, labels)| {
            labels.into_iter().enumerate().map(move |(index, label)| {
                serde_json::json!([
                    format!("{}.texts[{index}]", owner.as_str()),
                    {"text": label.text(), "font": label.font().path(), "font_size": label.font_size()},
                    label_style(label),
                ])
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_string(&entries).map_err(|error| error.to_string())
}

pub fn validate_labels(input: &str) -> Result<String, String> {
    let labels: Vec<serde_json::Value> = scene_logic::json::parse(input)?;
    if labels.len() > MAX_SCENE_LABELS {
        return Err("Invalid text validation batch".to_owned());
    }
    let results: Vec<_> = labels
        .iter()
        .map(|value| {
            use super::text_label::{error_code, has_label_fields, label};
            if !has_label_fields(value) {
                return serde_json::json!({"code": 1});
            }
            match label(value) {
                Ok(label) => label_style(label),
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
