use crate::Result;
use serde_json::{json, Value};

pub const TICKS_PER_SECOND: u64 = 60;

pub const MAX_TICKS: u64 = 60 * 60 * 60 * 12;

pub const MAX_STAGES: usize = 64;

pub const MAX_PROJECT_BYTES: usize = 12 * 1024 * 1024;

pub const DEFAULT_ALLY_ORIGIN: [f64; 2] = [525.0, 325.0];

pub const DEFAULT_ENEMY_ORIGIN: [f64; 2] = [275.0, 155.0];

pub const DEFAULT_BASIS_X: [f64; 2] = [57.0, 19.0];

pub const DEFAULT_BASIS_Y: [f64; 2] = [-57.0, 19.0];

pub(in crate::animation) const MAX_TARGET: f64 = 100_000.0;

pub(in crate::animation) const MAX_SPEED: f64 = 10_000.0;

pub(super) const MOVE_EPSILON: f64 = 1e-9;

fn pair(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array().filter(|a| a.len() == 2)?;
    let x = a[0].as_f64()?;
    let y = a[1].as_f64()?;
    if x.is_finite() && y.is_finite() {
        Some([x, y])
    } else {
        None
    }
}

pub fn default_stage_parameters() -> Value {
    json!({"ally_origin":DEFAULT_ALLY_ORIGIN,"enemy_origin":DEFAULT_ENEMY_ORIGIN,"basis_x":DEFAULT_BASIS_X,"basis_y":DEFAULT_BASIS_Y,"foot_anchor":[0.5,1.0],"global_scale":1.0,"viewport_size":[800,500]})
}

pub fn stage_world_position(layout: &Value, actor: &Value) -> Result<[f64; 2]> {
    let p = &layout["parameters"];
    let slot = actor["formation_slot"]
        .as_u64()
        .filter(|n| (1..=9).contains(n))
        .ok_or("formation_slot不正")? as i32;
    let (col, row) = (((slot - 1) % 3 - 1) as f64, ((slot - 1) / 3 - 1) as f64);
    let origin = pair(
        &p[match actor["team"].as_str() {
            Some("ally") => "ally_origin",
            Some("enemy") => "enemy_origin",
            _ => return Err("team不正".into()),
        }],
    )
    .ok_or("origin不正")?;
    let bx = pair(&p["basis_x"]).ok_or("basis_x不正")?;
    let by = pair(&p["basis_y"]).ok_or("basis_y不正")?;
    let offset = if actor.get("offset").is_some() {
        pair(&actor["offset"]).ok_or("offset不正")?
    } else {
        [0.0, 0.0]
    };
    let result = [
        origin[0] + bx[0] * col + by[0] * row + offset[0],
        origin[1] + bx[1] * col + by[1] * row + offset[1],
    ];
    if result.iter().all(|v| v.is_finite()) {
        Ok(result)
    } else {
        Err("位置が有限数ではありません".into())
    }
}

#[derive(Clone, Debug)]
pub struct Movement {
    pub target: [f64; 2],
    pub speed: f64,
    pub start_on_motion_start: bool,
}

pub fn parse_movement(v: &Value) -> Result<Option<Movement>> {
    if v.is_null() {
        return Ok(None);
    }
    let o = v.as_object().ok_or("movement不正")?;
    if o.keys()
        .any(|k| !["target", "speed_px_per_tick", "start_on"].contains(&k.as_str()))
    {
        return Err("movementに未対応フィールドがあります".into());
    }
    let target = pair(&v["target"])
        .filter(|p| p.iter().all(|x| x.abs() <= MAX_TARGET))
        .ok_or("移動先不正")?;
    let speed = v["speed_px_per_tick"]
        .as_f64()
        .filter(|x| *x > 0.0 && *x <= MAX_SPEED)
        .ok_or("移動速度不正")?;
    let start = match v.get("start_on") {
        None => false,
        Some(a) if a == "motion_end" => false,
        Some(a) if a == "motion_start" => true,
        _ => return Err("start_on不正".into()),
    };
    Ok(Some(Movement {
        target,
        speed,
        start_on_motion_start: start,
    }))
}
