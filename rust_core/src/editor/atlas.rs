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

/// Map a browser click back to atlas pixels and choose the smallest containing frame.
pub fn hit_frame(
    frames: &[[f64; 4]],
    pointer: [f64; 2],
    origin: [f64; 2],
    extent: [f64; 2],
    image: [f64; 2],
) -> Option<usize> {
    // Source position = (pointer - canvas origin) / displayed extent * original extent.
    let axis = |i: usize| (pointer[i] - origin[i]) / extent[i] * image[i];
    let (x, y) = (axis(0), axis(1));
    let mut best = None;
    for (index, &[left, top, width, height]) in frames.iter().enumerate() {
        if left <= x && x < left + width && top <= y && y < top + height {
            // Packed area = width * height. Equal areas retain the first frame.
            let area = width * height;
            if best.is_none_or(|(_, smallest)| area < smallest) {
                best = Some((index, area));
            }
        }
    }
    best.map(|(index, _)| index)
}
