//! Pure rotation and scale drags for the Scene authoring interfaces.
use crate::editor_snap::round_editor;
use std::f64::consts::{PI, TAU};

pub const MIN_SCALE: f64 = 0.02;
pub const MAX_SCALE: f64 = 32.0;
const MIN_HANDLE_DISTANCE: f64 = 0.0001;
const SCALE_PRECISION: f64 = 1000.0;
const ROTATION_STEP: f64 = PI / 12.0;

#[derive(Clone, Copy, Debug)]
pub struct TransformDrag {
    origin: [f64; 2],
    scale: [f64; 2],
    rotation: f64,
    start_local: [f64; 2],
    start_angle: f64,
}

impl TransformDrag {
    pub fn new(
        origin: [f64; 2],
        scale: [f64; 2],
        rotation: f64,
        pointer: [f64; 2],
    ) -> Option<Self> {
        if !origin
            .into_iter()
            .chain(scale)
            .chain([rotation])
            .chain(pointer)
            .all(f64::is_finite)
        {
            return None;
        }
        let start_local = rotation_local(origin, rotation, pointer)?;
        Some(Self {
            origin,
            scale,
            rotation,
            start_local,
            start_angle: (pointer[1] - origin[1]).atan2(pointer[0] - origin[0]),
        })
    }

    pub fn rotate(self, pointer: [f64; 2], snap: bool) -> Option<f64> {
        if !pointer.into_iter().all(f64::is_finite) {
            return None;
        }
        // New rotation = authored rotation + shortest displacement from the initial pointer angle.
        let angle = (pointer[1] - self.origin[1]).atan2(pointer[0] - self.origin[0]);
        let mut delta = angle - self.start_angle;
        if delta > PI {
            delta -= TAU;
        } else if delta < -PI {
            delta += TAU;
        }
        let rotation = self.rotation + delta;
        Some(if snap {
            round_editor(rotation / ROTATION_STEP) * ROTATION_STEP
        } else {
            rotation
        })
    }

    pub fn scale(self, pointer: [f64; 2], uniform: bool) -> Option<[f64; 2]> {
        let ratio = self.ratio(pointer)?;
        // Axis scale = initial scale × current rotation-local displacement / initial displacement.
        let mut scale = std::array::from_fn(|axis| {
            (self.scale[axis] * ratio[axis]).clamp(MIN_SCALE, MAX_SCALE)
        });
        if uniform {
            // Preserve aspect ratio with the smaller of the two clamped ratios.
            let ratio = (scale[0] / self.scale[0])
                .min(scale[1] / self.scale[1])
                .clamp(MIN_SCALE, MAX_SCALE);
            scale = self
                .scale
                .map(|value| (value * ratio).clamp(MIN_SCALE, MAX_SCALE));
        }
        scale
            .into_iter()
            .all(f64::is_finite)
            .then(|| scale.map(|value| (value * SCALE_PRECISION).round() / SCALE_PRECISION))
    }

    pub(crate) fn ratio(self, pointer: [f64; 2]) -> Option<[f64; 2]> {
        let local = rotation_local(self.origin, self.rotation, pointer)?;
        // Pointer ratio = current / initial displacement in the rotation-local axes.
        let ratio = std::array::from_fn(|axis| {
            if self.start_local[axis].abs() > MIN_HANDLE_DISTANCE {
                local[axis] / self.start_local[axis]
            } else {
                1.0
            }
        });
        ratio.into_iter().all(f64::is_finite).then_some(ratio)
    }
}

fn rotation_local(origin: [f64; 2], rotation: f64, pointer: [f64; 2]) -> Option<[f64; 2]> {
    let [x, y] = [pointer[0] - origin[0], pointer[1] - origin[1]];
    let (sin, cos) = rotation.sin_cos();
    // Inverse of the rotation matrix uses its adjugate divided by its determinant.
    let determinant = cos * cos - sin * -sin;
    let local = [
        (cos * x - -sin * y) / determinant,
        (-sin * x + cos * y) / determinant,
    ];
    local.into_iter().all(f64::is_finite).then_some(local)
}
