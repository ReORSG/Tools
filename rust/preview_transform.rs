use scene_logic::geometry::{Affine, SCENE_HEIGHT, SCENE_WIDTH};
use std::cell::{Cell, RefCell};
use std::f64::consts::{PI, TAU};

const MIN_SCALE: f64 = 0.02;
const MAX_SCALE: f64 = 32.0;
const MIN_HANDLE_DISTANCE: f64 = 0.0001;
const SCALE_PRECISION: f64 = 1000.0;
const ROTATION_STEP: f64 = PI / 12.0;
const INPUT_LIMIT: f64 = 1_000_000.0;
const SCALE_WHEEL_STEP: f64 = 0.1;
const SCALE_WHEEL_PRECISION: f64 = 10.0;

#[derive(Clone, Copy)]
struct TransformDrag {
    origin: [f64; 2],
    scale: [f64; 2],
    rotation: f64,
    local: Affine,
    start_local: [f64; 2],
    start_angle: f64,
}

thread_local! {
    static DRAG: Cell<Option<TransformDrag>> = const { Cell::new(None) };
    static SCALE: Cell<[f64; 2]> = const { Cell::new([1.0; 2]) };
    static TRANSLATED: RefCell<Vec<[f64; 2]>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transform_input(value: f64, kind: u32) -> f64 {
    if !value.is_finite() || value.abs() > INPUT_LIMIT {
        return f64::NAN;
    }
    match kind {
        0 => value,
        1 if (MIN_SCALE..=MAX_SCALE).contains(&value) => value,
        // Radians = degrees × π / 180, with the editor's authored operation order.
        2 => value * PI / 180.0,
        _ => f64::NAN,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_rotation_degrees(radians: f64) -> f64 {
    // Degrees = radians × 180 / π.
    radians * 180.0 / PI
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scale_wheel(value: f64, increase: bool) -> f64 {
    if !value.is_finite() {
        return f64::NAN;
    }
    let delta = if increase {
        SCALE_WHEEL_STEP
    } else {
        -SCALE_WHEEL_STEP
    };
    // Each wheel action adds one step and rounds to the nearest tenth before clamping.
    let next = super::preview_geometry::round_editor((value + delta) * SCALE_WHEEL_PRECISION)
        / SCALE_WHEEL_PRECISION;
    next.clamp(MIN_SCALE, MAX_SCALE)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_spawn_position(value: f64, step: f64, axis: usize) -> f64 {
    let Some(&extent) = [SCENE_WIDTH, SCENE_HEIGHT].get(axis) else {
        return f64::NAN;
    };
    if !value.is_finite() || !step.is_finite() || step <= 0.0 {
        return f64::NAN;
    }
    // New placement = nearest grid coordinate, constrained to the logical Scene extent.
    let half = extent / 2.0;
    (super::preview_geometry::round_editor(value / step) * step).clamp(-half, half)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transform_begin(
    px: f64,
    py: f64,
    sx: f64,
    sy: f64,
    rotation: f64,
    wx: f64,
    wy: f64,
) -> bool {
    DRAG.set(None);
    if ![px, py, sx, sy, rotation, wx, wy]
        .into_iter()
        .all(f64::is_finite)
    {
        return false;
    }
    let origin = [px, py];
    let local = Affine::placement(origin, [1.0; 2], rotation, [false; 2]);
    let Some(start_local) = local.unproject([wx, wy]) else {
        return false;
    };
    if !start_local.into_iter().all(f64::is_finite) {
        return false;
    }
    DRAG.set(Some(TransformDrag {
        origin,
        scale: [sx, sy],
        rotation,
        local,
        start_local,
        start_angle: (wy - py).atan2(wx - px),
    }));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transform_rotate(wx: f64, wy: f64, snap: bool) -> f64 {
    let Some(drag) = DRAG.get() else {
        return f64::NAN;
    };
    if ![wx, wy].into_iter().all(f64::is_finite) {
        return f64::NAN;
    }
    // New rotation = authored rotation + shortest angular displacement from the initial pointer.
    let angle = (wy - drag.origin[1]).atan2(wx - drag.origin[0]);
    let mut delta = angle - drag.start_angle;
    if delta > PI {
        delta -= TAU;
    } else if delta < -PI {
        delta += TAU;
    }
    let rotation = drag.rotation + delta;
    if snap {
        super::preview_geometry::round_editor(rotation / ROTATION_STEP) * ROTATION_STEP
    } else {
        rotation
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transform_scale(wx: f64, wy: f64, uniform: bool) -> bool {
    let Some(drag) = DRAG.get() else {
        return false;
    };
    if ![wx, wy].into_iter().all(f64::is_finite) {
        return false;
    }
    let Some(local) = drag.local.unproject([wx, wy]) else {
        return false;
    };
    if !local.into_iter().all(f64::is_finite) {
        return false;
    }
    // Axis scale = initial scale * current rotation-local displacement / initial displacement.
    let mut scale = std::array::from_fn(|axis| {
        let ratio = if drag.start_local[axis].abs() > MIN_HANDLE_DISTANCE {
            local[axis] / drag.start_local[axis]
        } else {
            1.0
        };
        (drag.scale[axis] * ratio).clamp(MIN_SCALE, MAX_SCALE)
    });
    if uniform {
        // Preserve aspect ratio using the smaller of the two clamped axis ratios.
        let ratio = (scale[0] / drag.scale[0])
            .min(scale[1] / drag.scale[1])
            .clamp(MIN_SCALE, MAX_SCALE);
        scale = drag
            .scale
            .map(|value| (value * ratio).clamp(MIN_SCALE, MAX_SCALE));
    }
    if !scale.into_iter().all(f64::is_finite) {
        return false;
    }
    SCALE.set(scale.map(|value| (value * SCALE_PRECISION).round() / SCALE_PRECISION));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transform_scale_value(axis: usize) -> f64 {
    SCALE.get()[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_translate_selection(
    start_x: f64,
    start_y: f64,
    target_x: f64,
    target_y: f64,
) -> bool {
    TRANSLATED.with_borrow_mut(Vec::clear);
    if ![start_x, start_y, target_x, target_y]
        .into_iter()
        .all(f64::is_finite)
    {
        return false;
    }
    super::preview_layout::with_input(|bytes| {
        let Ok(origins) = serde_json::from_slice::<Vec<[f64; 2]>>(bytes) else {
            return false;
        };
        // Every selected element receives the same delta from the primary element's initial position.
        let delta = [target_x - start_x, target_y - start_y];
        let translated: Vec<[f64; 2]> = origins
            .into_iter()
            .map(|origin| std::array::from_fn(|axis| origin[axis] + delta[axis]))
            .collect();
        if !translated.iter().flatten().all(|value| value.is_finite()) {
            return false;
        }
        TRANSLATED.replace(translated);
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_translated_value(index: usize, axis: usize) -> f64 {
    TRANSLATED.with_borrow(|positions| positions[index][axis])
}
