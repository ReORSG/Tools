use super::stage::{parse_movement, MAX_STAGES};
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Timeline projection used by the existing preset editor. Durations are supplied by the host.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInterval {
    pub motion: String,
    #[serde(rename = "stage_id")]
    pub stage_id: String,
    pub index: usize,
    pub start: u64,
    pub end: u64,
    pub next: u64,
    pub wait: u64,
    pub move_start: u64,
    pub move_end: u64,
    pub movement_ticks: u64,
    pub duration: u64,
    pub target: Option<[f64; 2]>,
}

pub fn preview_intervals(seq: &Value, durations: &[u64]) -> Result<Vec<PreviewInterval>> {
    let stages = seq["stages"].as_array().ok_or("Missing stages")?;
    let ids = seq["stage_ids"].as_array().ok_or("Missing stage IDs")?;
    if stages.len() != durations.len() || stages.len() != ids.len() || stages.len() > MAX_STAGES {
        return Err("Invalid stage arrays".into());
    }
    let mut tick = seq["start_tick"].as_u64().ok_or("Invalid start tick")?;
    // The existing preset editor measures movement duration from a zero origin;
    // actual stage drawing separately applies its configured ally origin.
    let mut previous = [0.0, 0.0];
    let mut result = Vec::with_capacity(stages.len());
    for (index, name) in stages.iter().enumerate() {
        let duration = durations[index].max(1);
        let wait = seq["wait_after_ticks"][index].as_u64().unwrap_or(0);
        let movement = parse_movement(&seq["movement_after"][index])?;
        let start = tick;
        let end = start.checked_add(duration).ok_or("Timeline overflow")?;
        // movement ticks = ceil(Euclidean distance / speed), with zero distance taking zero ticks.
        let movement_ticks = if let Some(movement) = &movement {
            let distance =
                (movement.target[0] - previous[0]).hypot(movement.target[1] - previous[1]);
            previous = movement.target;
            let travel = (distance / movement.speed).ceil();
            if !travel.is_finite() || travel > crate::MAX_SAFE_COUNT as f64 {
                return Err("Movement duration exceeds limit".into());
            }
            travel as u64
        } else {
            0
        };
        let move_start = if movement.as_ref().is_some_and(|m| m.start_on_motion_start) {
            start
        } else {
            end
        };
        let move_end = move_start
            .checked_add(movement_ticks)
            .ok_or("Timeline overflow")?;
        tick = end
            .max(move_end)
            .checked_add(wait)
            .ok_or("Timeline overflow")?;
        if tick > crate::MAX_SAFE_COUNT {
            return Err("Timeline duration exceeds limit".into());
        }
        result.push(PreviewInterval {
            motion: name.as_str().ok_or("Invalid motion")?.into(),
            stage_id: ids[index].as_str().ok_or("Invalid stage ID")?.into(),
            index,
            start,
            end,
            next: tick,
            wait,
            move_start,
            move_end,
            movement_ticks,
            duration,
            target: movement.map(|m| m.target),
        });
    }
    Ok(result)
}

pub fn preview_marker_tick(when: &Value, interval: &PreviewInterval) -> u64 {
    let base = if when["anchor"] == "stage_end" {
        interval.end
    } else {
        interval.start
    };
    base.saturating_add_signed(when["offset_ticks"].as_i64().unwrap_or(0))
}

pub fn preview_position(
    intervals: &[PreviewInterval],
    mut origin: [f64; 2],
    tick: u64,
) -> [f64; 2] {
    for interval in intervals {
        if let Some(target) = interval.target {
            if tick < interval.move_start {
                break;
            }
            if tick < interval.move_end && interval.move_end > interval.move_start {
                // Position = origin + (target - origin) * elapsed / movement duration.
                let fraction = (tick - interval.move_start) as f64
                    / (interval.move_end - interval.move_start) as f64;
                return [
                    origin[0] + (target[0] - origin[0]) * fraction,
                    origin[1] + (target[1] - origin[1]) * fraction,
                ];
            }
            origin = target;
        }
    }
    origin
}
