use serde_json::{json, Value};

const SHEET_LIMIT: f64 = 1600.0;
const FIT_PADDING: f64 = 24.0;

pub(crate) fn sheet([width, height]: [f64; 2]) -> Value {
    // Scale = min(1, limit / longest side). Canvas dimensions round to the nearest pixel.
    let scale = (SHEET_LIMIT / width.max(height)).min(1.0);
    json!({"scale":scale,"width":(width*scale).round().max(1.0),"height":(height*scale).round().max(1.0)})
}

pub(crate) fn fit([width, height]: [f64; 2], bounds: [f64; 2]) -> f64 {
    // Zoom = clamp(min((available - padding) / pixels) over both axes, 0.05, 3).
    let x = (bounds[0] - FIT_PADDING) / width.max(1.0);
    let y = (bounds[1] - FIT_PADDING) / height.max(1.0);
    x.min(y).clamp(0.05, 3.0)
}
