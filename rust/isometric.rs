use scene_logic::isometric::{Isometric, IsometricError};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

pub fn project_coordinates(
    grid: [f64; 3],
    tile: [f64; 2],
    snap: bool,
    world: Option<[f64; 2]>,
) -> Result<(Isometric, [f64; 2]), IsometricError> {
    let iso = Isometric::new(grid, tile, snap)?;
    match world {
        Some(position) => iso.update_from_world(position),
        None => iso.set_snap(snap, iso.world()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn project(input: &str) -> Result<String, String> {
    let input: Value = scene_logic::json::parse(input)?;
    let number =
        |key: &str, index: usize| input[key][index].as_f64().ok_or("Invalid isometric number");
    let grid = [number("grid", 0)?, number("grid", 1)?, number("grid", 2)?];
    let tile = [number("tile", 0)?, number("tile", 1)?];
    let snap = input["snap"].as_bool().ok_or("Invalid isometric snap")?;
    let world = if input["world"].is_null() {
        None
    } else {
        Some([number("world", 0)?, number("world", 1)?])
    };
    let (iso, world) =
        project_coordinates(grid, tile, snap, world).map_err(|error| format!("{error:?}"))?;
    Ok(serde_json::json!({"grid": iso.grid(), "world": world}).to_string())
}
