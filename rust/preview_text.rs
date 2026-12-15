use crate::preview_geometry::{RASTER_TO_LOCAL, WORLD_TO_CANVAS};
use scene_logic::drawing::Rect;
use scene_logic::geometry::Affine;
use serde_json::Value;
use std::cell::Cell;

#[derive(Clone, Copy)]
struct LabelGeometry {
    matrix: Affine,
    bounds: Rect,
}

thread_local! {
    static LABEL: Cell<Option<LabelGeometry>> = const { Cell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_text_validate() -> u32 {
    super::preview_layout::with_input(|bytes| {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return 1;
        };
        super::text_label::validation_code(&value)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn text_geometry(
    px: f64,
    py: f64,
    sx: f64,
    sy: f64,
    angle: f64,
    flip: u32,
    offset_x: f64,
    offset_y: f64,
    width: f64,
    height: f64,
) {
    let flip = [flip & 1 != 0, flip & 2 != 0];
    let owner = Affine::placement([px, py], [sx, sy], angle, flip);
    let label = Affine::placement([offset_x, offset_y], [1.0; 2], 0.0, flip);
    // Canvas = viewport center * Y reflection * world label * raster Y reflection.
    let size = [width, height];
    LABEL.set(Some(LabelGeometry {
        matrix: WORLD_TO_CANVAS
            .compose(owner)
            .compose(label)
            .compose(RASTER_TO_LOCAL),
        bounds: Rect {
            origin: size.map(|side| -side / 2.0),
            size,
        },
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn text_matrix(index: usize) -> f64 {
    LABEL.get().expect("missing label geometry").matrix.0[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn text_corner(index: usize, axis: usize) -> f64 {
    let geometry = LABEL.get().expect("missing label geometry");
    let [x, y] = geometry.bounds.origin;
    let [width, height] = geometry.bounds.size;
    let corners = [
        [x, y],
        [x + width, y],
        [x + width, y + height],
        [x, y + height],
    ];
    geometry.matrix.project(corners[index])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn text_hit(x: f64, y: f64) -> u32 {
    let geometry = LABEL.get().expect("missing label geometry");
    u32::from(geometry.matrix.unproject([x, y]).is_some_and(|point| {
        point.into_iter().enumerate().all(|(axis, value)| {
            let start = geometry.bounds.origin[axis];
            (start..=start + geometry.bounds.size[axis]).contains(&value)
        })
    }))
}
