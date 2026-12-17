use super::isometric::project_coordinates;
use scene_logic::isometric::DEFAULT_TILE;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

const POSITION_LIMIT: f64 = 1_000_000.0;
const SNAP_TOLERANCE: f64 = 1e-6;

thread_local! {
    static POSITION: Cell<[f64; 5]> = const { Cell::new([0.0; 5]) };
    static NUDGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_nudge(dx: f64, dy: f64, large: bool) -> usize {
    NUDGE.with_borrow_mut(Vec::clear);
    let result = super::preview_layout::with_input(|bytes| {
        let request: Value = serde_json::from_slice(bytes).ok()?;
        let rows = request["rows"].as_array()?;
        let tile = rows
            .iter()
            .find(|row| row["iso"][5].as_bool() == Some(true));
        let step = if large { 10.0 } else { 1.0 };
        // World displacement = direction × step × first snapped object's tile size.
        let delta = [dx, dy].map(|axis| axis * step);
        let delta = if let Some(row) = tile {
            [
                delta[0] * row["iso"][3].as_f64()?,
                delta[1] * row["iso"][4].as_f64()?,
            ]
        } else {
            delta
        };
        rows.iter()
            .map(|row| nudge_row(row, &request["typed"], delta))
            .collect::<Option<Vec<_>>>()
    });
    let Some(result) = result else {
        return 0;
    };
    let bytes = json!(result).to_string().into_bytes();
    let length = bytes.len();
    NUDGE.replace(bytes);
    length
}

fn nudge_row(row: &Value, typed: &Value, delta: [f64; 2]) -> Option<Value> {
    let mut position = [row["px"].as_f64()?, row["py"].as_f64()?];
    let mut iso = if row["iso"].is_null() {
        None
    } else {
        let v = &row["iso"];
        Some(
            scene_logic::isometric::Isometric::new(
                [v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?],
                [v[3].as_f64()?, v[4].as_f64()?],
                v[5].as_bool()?,
            )
            .ok()?,
        )
    };
    if !typed.is_null() {
        let axis = usize::try_from(typed[0].as_u64()?).ok()?;
        let value = typed[1].as_f64()?;
        if value.abs() > POSITION_LIMIT {
            return None;
        }
        *position.get_mut(axis)? = value;
        if let Some(model) = iso {
            let (updated, world) = model.update_from_world(position).ok()?;
            iso = Some(updated);
            position = world;
        }
    }
    // Target position = prepared world position + shared displacement.
    let desired = [position[0] + delta[0], position[1] + delta[1]];
    position = desired;
    if let Some(model) = iso {
        let (updated, world) = model.update_from_world(desired).ok()?;
        iso = Some(updated);
        position = world;
    }
    if position.iter().zip(desired).any(|(actual, target)| {
        !actual.is_finite()
            || actual.abs() > POSITION_LIMIT
            || (actual - target).abs() > SNAP_TOLERANCE
    }) {
        return None;
    }
    Some(json!([position, iso.map(|model| model.grid())]))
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
