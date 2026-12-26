//! Scene editor snapping shared by native and WebView tools.
const SNAP_TOLERANCE: f64 = 10.0;
const MIN_TOLERANCE_ZOOM: f64 = 0.2;

pub type Extent = ([f64; 4], [f64; 2]);
pub type Peer = ([f64; 2], Extent);

pub fn round_editor(value: f64) -> f64 {
    // Negative half-integers round toward positive infinity as in the existing editor.
    if value.fract() == -0.5 {
        value.ceil()
    } else {
        value.round()
    }
}

pub fn snap(
    position: [f64; 2],
    step: f64,
    zoom: f64,
    scene_size: [f64; 2],
    options: [bool; 2],
    extent: Extent,
    peers: &[Peer],
) -> Option<[f64; 4]> {
    if ![position[0], position[1], step, zoom]
        .into_iter()
        .all(f64::is_finite)
        || step <= 0.0
        || zoom <= 0.0
    {
        return None;
    }
    // Grid location = round(position / grid step) × grid step.
    let step = step.max(1.0);
    let position = position.map(|value| round_editor(value / step) * step);
    let [align, gap] = options;
    if !align && !gap {
        return Some([position[0], position[1], f64::NAN, f64::NAN]);
    }
    let half = half_extent(extent);
    let peers = peers
        .iter()
        .map(|(center, extent)| (*center, half_extent(*extent)))
        .collect::<Vec<_>>();
    // Alignment tolerance follows the editor's view zoom, in logical Scene coordinates.
    let tolerance = SNAP_TOLERANCE / zoom.max(MIN_TOLERANCE_ZOOM);
    let results: [(f64, f64); 2] = std::array::from_fn(|axis| {
        snap_axis(
            position[axis],
            half[axis],
            scene_size[axis],
            tolerance,
            align,
            gap,
            peers
                .iter()
                .map(|(center, half)| (center[axis], half[axis])),
        )
    });
    Some([results[0].0, results[1].0, results[0].1, results[1].1])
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
