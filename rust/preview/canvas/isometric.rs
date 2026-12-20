#[path = "editor_nudge.rs"]
mod editor_nudge;
use crate::isometric::project_coordinates;
use scene_logic::isometric::DEFAULT_TILE;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

thread_local! {
    static POSITION: Cell<[f64; 5]> = const { Cell::new([0.0; 5]) };
    static NUDGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_nudge(dx: f64, dy: f64, large: bool) -> usize {
    NUDGE.with_borrow_mut(Vec::clear);
    let result = crate::preview::input_buffer::with_input(|bytes| {
        let request: Value = serde_json::from_slice(bytes).ok()?;
        editor_nudge::nudge(&request, dx, dy, large)
    });
    let Some(result) = result else {
        return 0;
    };
    let bytes = json!(result).to_string().into_bytes();
    let length = bytes.len();
    NUDGE.replace(bytes);
    length
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_nudge_bytes() -> *const u8 {
    NUDGE.with_borrow(|bytes| bytes.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn iso_default_tile(axis: usize) -> f64 {
    DEFAULT_TILE[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn iso_calculate(
    x: f64,
    y: f64,
    z: f64,
    width: f64,
    height: f64,
    snap: u32,
    from_world: u32,
    px: f64,
    py: f64,
) -> u32 {
    let world = (from_world != 0).then_some([px, py]);
    let Ok((isometric, [px, py])) =
        project_coordinates([x, y, z], [width, height], snap != 0, world)
    else {
        return 0;
    };
    let [x, y, z] = isometric.grid();
    POSITION.set([x, y, z, px, py]);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn iso_value(index: usize) -> f64 {
    POSITION.get()[index]
}
