use super::isometric::project_coordinates;
use scene_logic::isometric::DEFAULT_TILE;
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
