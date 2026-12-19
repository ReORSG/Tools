use serde_json::{Value, json};

const POSITION_LIMIT: f64 = 1_000_000.0;
const SNAP_TOLERANCE: f64 = 1e-6;

pub fn nudge(request: &Value, dx: f64, dy: f64, large: bool) -> Option<Vec<Value>> {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_move_is_atomic_at_coordinate_limit() {
        let request = json!({"rows":[{"px":0,"py":0},{"px":999999,"py":0}]});
        assert!(nudge(&request, 1.0, 0.0, true).is_none());
        let result = nudge(&request, 1.0, 0.0, false).unwrap();
        assert_eq!(result[0][0], json!([1.0, 0.0]));
        assert_eq!(result[1][0], json!([1000000.0, 0.0]));
    }
}
