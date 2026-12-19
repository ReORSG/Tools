//! Shared editor camera controls used by native and WebView Scene editors.
pub fn zoom(current: f64, action: u32) -> f64 {
    const MIN_ZOOM: f64 = 0.25;
    const MAX_ZOOM: f64 = 4.0;
    const BUTTON_FACTOR: f64 = 1.25;
    const WHEEL_OUT_FACTOR: f64 = 0.9;
    const WHEEL_IN_FACTOR: f64 = 1.1;
    // New zoom = current zoom × input-specific factor, bounded to the editor range.
    match action {
        0 => (current / BUTTON_FACTOR).max(MIN_ZOOM),
        1 => (current * BUTTON_FACTOR).min(MAX_ZOOM),
        2 => (current * WHEEL_OUT_FACTOR).clamp(MIN_ZOOM, MAX_ZOOM),
        3 => (current * WHEEL_IN_FACTOR).clamp(MIN_ZOOM, MAX_ZOOM),
        _ => current,
    }
}

pub fn pan(origin: f64, client_delta: f64, css_extent: f64, zoom: f64, extent: f64) -> f64 {
    // Pan = original pan + CSS displacement × logical extent / (CSS extent × zoom).
    (origin + client_delta * extent / (css_extent * zoom)).clamp(-extent, extent)
}

pub fn marquee_intersects(
    start: [f64; 2],
    end: [f64; 2],
    origin: [f64; 2],
    size: [f64; 2],
) -> bool {
    // Inclusive overlap between the selection interval and transformed asset bounds on both axes.
    (0..2).all(|axis| {
        origin[axis] <= start[axis].max(end[axis])
            && origin[axis] + size[axis] >= start[axis].min(end[axis])
    })
}
