use scene_logic::isometric::Isometric;
use serde_json::Value;

pub fn project(input: &str) -> Result<String, String> {
    let input: Value = scene_logic::json::parse(input)?;
    let number =
        |key: &str, index: usize| input[key][index].as_f64().ok_or("Invalid isometric number");
    let grid = [number("grid", 0)?, number("grid", 1)?, number("grid", 2)?];
    let tile = [number("tile", 0)?, number("tile", 1)?];
    let snap = input["snap"].as_bool().ok_or("Invalid isometric snap")?;
    let iso = Isometric::new(grid, tile, snap).map_err(|error| format!("{error:?}"))?;
    let (iso, world) = if input["world"].is_null() {
        iso.set_snap(snap, iso.world())
    } else {
        iso.update_from_world([number("world", 0)?, number("world", 1)?])
    }
    .map_err(|error| format!("{error:?}"))?;
    Ok(serde_json::json!({"grid": iso.grid(), "world": world}).to_string())
}
