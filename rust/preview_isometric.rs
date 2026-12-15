use scene_logic::isometric::{DEFAULT_TILE, Isometric};
use std::cell::Cell;

thread_local! {
    static POSITION: Cell<[f64; 5]> = const { Cell::new([0.0; 5]) };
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
    let snap = snap != 0;
    let result = Isometric::new([x, y, z], [width, height], snap).and_then(|isometric| {
        if from_world != 0 {
            isometric.update_from_world([px, py])
        } else {
            isometric.set_snap(snap, isometric.world())
        }
    });
    let Ok((isometric, [px, py])) = result else {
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
