use scene_logic::geometry::{SCENE_HEIGHT, SCENE_WIDTH};
use std::cell::Cell;

const SNAP_TOLERANCE: f64 = 10.0;
const MIN_TOLERANCE_ZOOM: f64 = 0.2;

type Extent = ([f64; 4], [f64; 2]);
type Peer = ([f64; 2], Extent);

thread_local! {
    static RESULT: Cell<[f64; 4]> = const { Cell::new([f64::NAN; 4]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_snap(
    x: f64,
    y: f64,
    step: f64,
    zoom: f64,
    align: bool,
    gap: bool,
) -> bool {
    RESULT.set([f64::NAN; 4]);
    if ![x, y, step, zoom].into_iter().all(f64::is_finite) || step <= 0.0 || zoom <= 0.0 {
        return false;
    }
    // Grid location = round(position / grid step) * grid step.
    let step = step.max(1.0);
    let position = [x, y].map(|value| super::preview_geometry::round_editor(value / step) * step);
    if !align && !gap {
        RESULT.set([position[0], position[1], f64::NAN, f64::NAN]);
        return true;
    }
    super::preview_layout::with_input(|bytes| {
        let Ok((extent, peers)) = serde_json::from_slice::<(Extent, Vec<Peer>)>(bytes) else {
            return false;
        };
        let half = half_extent(extent);
        let peers: Vec<_> = peers
            .into_iter()
            .map(|(center, extent)| (center, half_extent(extent)))
            .collect();
        // Alignment tolerance follows the editor's view zoom, in logical Scene coordinates.
        let tolerance = SNAP_TOLERANCE / zoom.max(MIN_TOLERANCE_ZOOM);
        let results: [(f64, f64); 2] = std::array::from_fn(|axis| {
            snap_axis(
                position[axis],
                half[axis],
                [SCENE_WIDTH, SCENE_HEIGHT][axis],
                tolerance,
                align,
                gap,
                peers
                    .iter()
                    .map(|(center, half)| (center[axis], half[axis])),
            )
        });
        RESULT.set([results[0].0, results[1].0, results[0].1, results[1].1]);
        true
    })
}

fn half_extent((bounds, scale): Extent) -> [f64; 2] {
    // Half of the scaled unrotated source extent, preserving the editor alignment policy.
    [
        (bounds[2] - bounds[0]) * scale[0].abs() / 2.0,
        (bounds[3] - bounds[1]) * scale[1].abs() / 2.0,
    ]
}

fn snap_axis(
    position: f64,
    half: f64,
    scene_extent: f64,
    tolerance: f64,
    align: bool,
    gap: bool,
    peers: impl Iterator<Item = (f64, f64)>,
) -> (f64, f64) {
    let mut targets = vec![-scene_extent / 2.0, 0.0, scene_extent / 2.0];
    let mut centers = Vec::new();
    for (center, half) in peers {
        targets.extend([center - half, center, center + half]);
        centers.push(center);
    }
    let mut best_distance = tolerance + 1.0;
    let mut best_offset = 0.0;
    let mut guide = f64::NAN;
    let mut consider = |point: f64, target: f64| {
        // Move only by the smallest target minus moving point displacement.
        let offset = target - point;
        if offset.abs() < best_distance {
            best_distance = offset.abs();
            best_offset = offset;
            guide = target;
        }
    };
    if align {
        for point in [position - half, position, position + half] {
            for &target in &targets {
                consider(point, target);
            }
        }
    }
    if gap {
        centers.sort_by(f64::total_cmp);
        for pair in centers.windows(2) {
            // Equal spacing candidate = midpoint of adjacent peer centers.
            consider(position, (pair[0] + pair[1]) / 2.0);
        }
    }
    (position + best_offset, guide)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_snap_value(index: usize) -> f64 {
    RESULT.get()[index]
}
