use crate::window_raster::RasterPatch;
use scene_logic::{
    uv::{TextureSize, UvRect},
    window::{Fill, MAX_BASE_SIDE, OutputLimits, SliceMode, Window, WindowError},
};
use serde_json::Value;
use std::cell::{Cell, RefCell};

thread_local! {
    static PATCHES: RefCell<Vec<[u32; 10]>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: Cell<[u32; 2]> = const { Cell::new([0; 2]) };
    static DEFAULTS: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
    static EDITOR_EDGES: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn window_scaled_dimension(base: f64, scale: f64) -> f64 {
    // The draft extent is base × scale, rounded to the nearest even pixel
    // at ties, as in the validated SceneLogic window plan.
    (base * scale).round_ties_even()
}

#[unsafe(no_mangle)]
pub extern "C" fn window_new_defaults(width: u32, height: u32) -> bool {
    DEFAULTS.set([0; 4]);
    if width < 3 || height < 3 {
        return false;
    }
    // New placement uses 1.5 times the source dimensions, with fixed borders of one fifth.
    let size = [width, height].map(|extent| {
        window_scaled_dimension(f64::from(extent), 1.5).min(f64::from(MAX_BASE_SIDE)) as u32
    });
    let [left, top] = [width, height].map(|extent| (extent / 5).max(1));
    DEFAULTS.set([size[0], size[1], left, top]);
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn window_default_value(index: usize) -> u32 {
    DEFAULTS.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn window_default_border(extent: f64, base: f64, scale: f64) -> f64 {
    if ![extent, base, scale].into_iter().all(f64::is_finite) {
        return f64::NAN;
    }
    // Limit each equal border to half of the smallest extent minus one center pixel.
    let available = extent.min(base).min(window_scaled_dimension(base, scale));
    (extent / 5.0)
        .floor()
        .min(((available - 1.0) / 2.0).floor())
        .max(1.0)
}

fn active_edges(mode: u32) -> Option<[bool; 4]> {
    match mode {
        0 => Some([true; 4]),
        1 => Some([true, true, false, false]),
        2 => Some([false, false, true, true]),
        _ => None,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn window_mode_edges(
    mode: u32,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    default_x: f64,
    default_y: f64,
) -> bool {
    let Some(active) = active_edges(mode) else {
        return false;
    };
    let edges = [left, right, top, bottom];
    let defaults = [default_x, default_x, default_y, default_y];
    EDITOR_EDGES.set(std::array::from_fn(|index| {
        if !active[index] {
            0.0
        } else if edges[index] < 1.0 {
            defaults[index]
        } else {
            edges[index]
        }
    }));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn window_mode_edge(index: usize) -> f64 {
    EDITOR_EDGES.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn window_guide_pick() -> i32 {
    const HANDLE_TOLERANCE: f64 = 14.0;
    crate::preview::input_buffer::with_input(|bytes| {
        type GuideInput = (u32, [Option<f64>; 4], [f64; 2], [f64; 2], [f64; 2]);
        let Ok((mode, edges, source, canvas, point)) = serde_json::from_slice::<GuideInput>(bytes)
        else {
            return -1;
        };
        let Some(active) = active_edges(mode) else {
            return -1;
        };
        if source
            .into_iter()
            .chain(canvas)
            .any(|extent| !extent.is_finite() || extent <= 0.0)
        {
            return -1;
        }
        let mut nearest = None;
        let mut best = HANDLE_TOLERANCE;
        for (index, edge) in edges.into_iter().enumerate() {
            let Some(edge) = edge.filter(|_| active[index]) else {
                continue;
            };
            let axis = index / 2;
            // Pointer source coordinate = CSS position * source extent / CSS extent.
            let coordinate = point[axis] * source[axis] / canvas[axis];
            let guide = if index.is_multiple_of(2) {
                edge
            } else {
                source[axis] - edge
            };
            let distance = (coordinate - guide).abs() * canvas[axis] / source[axis];
            if distance < best || (nearest.is_none() && distance == best) {
                best = distance;
                nearest = Some(index);
            }
        }
        nearest.map_or(-1, |index| index as i32)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn window_guide_drag(
    index: u32,
    coordinate: f64,
    source: f64,
    canvas: f64,
    base: f64,
    scale: f64,
    opposite: f64,
) -> f64 {
    if index >= 4
        || ![coordinate, source, canvas, base, scale]
            .into_iter()
            .all(f64::is_finite)
        || source <= 0.0
        || canvas <= 0.0
    {
        return f64::NAN;
    }
    // Border limit = smallest source, base or rendered extent minus opposite border and one center pixel.
    let opposite = if opposite.is_finite() && opposite != 0.0 {
        opposite
    } else {
        1.0
    };
    let limit =
        (source.min(base).min(window_scaled_dimension(base, scale)) - opposite - 1.0).floor();
    if limit < 1.0 {
        return f64::NAN;
    }
    let position = coordinate * source / canvas;
    let edge = if index.is_multiple_of(2) {
        position
    } else {
        source - position
    };
    crate::preview::canvas::geometry::round_editor(edge).clamp(1.0, limit)
}

#[unsafe(no_mangle)]
pub extern "C" fn window_editor_validate() -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok((record, source)) = serde_json::from_slice::<(Value, Option<[u32; 2]>)>(bytes)
        else {
            return 10;
        };
        let pixel = |section: &str, key: &str| {
            record[section][key]
                .as_f64()
                .filter(|value| {
                    value.fract() == 0.0 && (0.0..=f64::from(MAX_BASE_SIDE)).contains(value)
                })
                .map(|value| value as u32)
        };
        let (Some(width), Some(height), Some(left), Some(right), Some(top), Some(bottom)) = (
            pixel("size", "width"),
            pixel("size", "height"),
            pixel("slice", "left"),
            pixel("slice", "right"),
            pixel("slice", "top"),
            pixel("slice", "bottom"),
        ) else {
            return 1;
        };
        if width == 0 || height == 0 {
            return 2;
        }
        let mode = match record.get("slice_mode").map(Value::as_str) {
            None | Some(Some("nine")) => SliceMode::Nine,
            Some(Some("horizontal")) => SliceMode::Horizontal,
            Some(Some("vertical")) => SliceMode::Vertical,
            _ => return 3,
        };
        let fill = match record.get("fill").map(Value::as_str) {
            None | Some(Some("repeat")) => Fill::Repeat,
            Some(Some("stretch")) => Fill::Stretch,
            _ => return 4,
        };
        let scale = |key: &str| {
            record
                .get(key)
                .map_or(1.0, |value| value.as_f64().unwrap_or(f64::NAN))
        };
        let window = Window {
            size: [width, height],
            scale: [scale("sx"), scale("sy")],
            edges: [[left, right], [top, bottom]],
            mode,
            fill,
        };
        let result = if let Some([width, height]) = source {
            TextureSize::new(width, height)
                .ok_or(WindowError::InvalidCrop)
                .and_then(|texture| {
                    window
                        .geometry(texture, UvRect::FULL, OutputLimits::UNBOUNDED)
                        .map(|_| ())
                })
        } else {
            window.output_size(OutputLimits::UNBOUNDED).map(|_| ())
        };
        match result {
            Ok(()) => 0,
            Err(_)
                if window
                    .size
                    .into_iter()
                    .zip(window.scale)
                    .any(|(size, scale)| window_scaled_dimension(f64::from(size), scale) < 1.0) =>
            {
                5
            }
            Err(WindowError::InvalidEdges) => {
                let missing = match mode {
                    SliceMode::Nine => [left, right, top, bottom].contains(&0),
                    SliceMode::Horizontal => [left, right].contains(&0),
                    SliceMode::Vertical => [top, bottom].contains(&0),
                };
                if missing { 6 } else { 7 }
            }
            Err(WindowError::InvalidBase | WindowError::InvalidOutput) => 8,
            Err(WindowError::InvalidCrop) => 9,
            Err(_) => 10,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patches(
    width: u32,
    height: u32,
    sx: f64,
    sy: f64,
    left: u32,
    right: u32,
    top: u32,
    bottom: u32,
    mode: u32,
    repeat: u32,
    source_width: u32,
    source_height: u32,
    max_side: u32,
    max_pixels: u32,
) -> usize {
    PATCHES.with_borrow_mut(|patches| {
        patches.clear();
        OUTPUT.set([0; 2]);
        let window = Window {
            size: [width, height],
            scale: [sx, sy],
            edges: [[left, right], [top, bottom]],
            mode: match mode {
                0 => SliceMode::Nine,
                1 => SliceMode::Horizontal,
                2 => SliceMode::Vertical,
                _ => return 0,
            },
            fill: if repeat == 0 {
                Fill::Stretch
            } else {
                Fill::Repeat
            },
        };
        let limits = if max_side == 0 && max_pixels == 0 {
            OutputLimits::UNBOUNDED
        } else {
            OutputLimits {
                max_side,
                max_pixels: u64::from(max_pixels),
            }
        };
        if source_width == 0 && source_height == 0 {
            if let Ok(size) = window.output_size(limits) {
                OUTPUT.set(size);
                return 1;
            }
            return 0;
        }
        let Some(texture) = TextureSize::new(source_width, source_height) else {
            return 0;
        };
        let Ok(geometry) = window.geometry(texture, UvRect::FULL, limits) else {
            return 0;
        };
        for patch in geometry.patches {
            let Some(patch) = RasterPatch::from_plan(patch, texture) else {
                patches.clear();
                return 0;
            };
            let [x, y] = patch.crop.origin();
            let [sw, sh] = patch.crop.size();
            let [dx, dy] = patch.origin;
            let [dw, dh] = patch.size;
            // Repeated axes retain the source size, while stretched axes use the destination size.
            let tw = if patch.repeat[0] { sw } else { dw };
            let th = if patch.repeat[1] { sh } else { dh };
            patches.push([x, y, sw, sh, dx, dy, dw, dh, tw, th]);
        }
        OUTPUT.set(geometry.size);
        patches.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn window_output_extent(axis: usize) -> u32 {
    OUTPUT.get()[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patch_count() -> usize {
    PATCHES.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patch_value(patch: usize, field: usize) -> u32 {
    PATCHES.with_borrow(|patches| patches[patch][field])
}
