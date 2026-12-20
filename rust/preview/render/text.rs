use crate::preview::canvas::geometry::canvas_raster_transform;
use crate::preview::canvas::scroll_state::{active_viewport, preview_scroll_position};
use scene_logic::button::pressed_transform;
use scene_logic::drawing::Rect;
use scene_logic::geometry::Affine;
use scene_logic::text::TextPlacement;
use serde_json::Value;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy)]
struct LabelGeometry {
    world: Affine,
    matrix: Affine,
    bounds: Rect,
}

thread_local! {
    static LABEL: Cell<Option<LabelGeometry>> = const { Cell::new(None) };
    static RASTER_KEY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_text_raster_key() -> usize {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return 0;
        };
        if !crate::text_label::has_label_fields(&value) {
            return 0;
        }
        let Ok(label) = crate::text_label::label(&value) else {
            return 0;
        };
        RASTER_KEY.with_borrow_mut(|key| {
            key.clear();
            let fields = crate::text_label::raster_key_fields(label);
            serde_json::to_writer(&mut *key, &fields).map_or(0, |()| key.len())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_text_raster_key_data() -> *const u8 {
    RASTER_KEY.with_borrow(|key| key.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_text_validate() -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return 1;
        };
        crate::text_label::validation_code(&value)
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
    width: u32,
    height: u32,
    press: f64,
) -> u32 {
    let flip = [flip & 1 != 0, flip & 2 != 0];
    let owner = Affine::placement([px, py], [sx, sy], angle, flip);
    let owner = pressed_transform(owner, press).unwrap_or(owner);
    let placement = TextPlacement::new(owner, flip, [offset_x, offset_y], [width, height]);
    let geometry = canvas_raster_transform(placement.matrix).map(|matrix| LabelGeometry {
        matrix,
        world: placement.matrix,
        bounds: placement.bounds,
    });
    LABEL.set(geometry);
    u32::from(geometry.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn text_apply_scroll(x: f64, y: f64) -> u32 {
    let Some(position) =
        active_viewport().and_then(|viewport| preview_scroll_position(viewport, [x, y]))
    else {
        return 0;
    };
    let geometry = LABEL.get().and_then(|geometry| {
        let matrix = canvas_raster_transform(position.move_content(geometry.world))?;
        Some(LabelGeometry { matrix, ..geometry })
    });
    LABEL.set(geometry);
    u32::from(geometry.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn text_matrix(index: usize) -> f64 {
    LABEL.get().expect("missing label geometry").matrix.0[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn text_corner(index: usize, axis: usize) -> f64 {
    let geometry = LABEL.get().expect("missing label geometry");
    let corners = geometry.bounds.corners();
    geometry.matrix.project(corners[[0, 1, 3, 2][index]])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn text_destination(index: usize) -> f64 {
    let geometry = LABEL.get().expect("missing label geometry");
    let [x, y] = geometry.bounds.origin;
    let [width, height] = geometry.bounds.size;
    [x, y, width, height][index]
}

#[unsafe(no_mangle)]
pub extern "C" fn text_hit(x: f64, y: f64) -> u32 {
    let geometry = LABEL.get().expect("missing label geometry");
    u32::from(
        geometry
            .matrix
            .unproject([x, y])
            .is_some_and(|point| geometry.bounds.contains(point)),
    )
}
