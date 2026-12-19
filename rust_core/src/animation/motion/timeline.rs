use super::stage::{parse_movement, stage_world_position, MAX_STAGES, MAX_TICKS, MOVE_EPSILON};
use crate::Result;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize)]
pub struct Interval {
    pub sequence_id: String,
    pub actor_id: String,
    pub stage_index: usize,
    pub stage_id: String,
    pub motion: String,
    pub start_tick: u64,
    pub end_tick: u64,
    pub move_start_tick: u64,
    pub move_end_tick: u64,
    pub movement_start: [f64; 2],
    pub movement_target: Option<[f64; 2]>,
    pub movement_ticks: u64,
    pub wait_after_ticks: u64,
    pub next_start_tick: u64,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub message_ja: String,
    pub source_path: String,
    pub recoverable: bool,
    pub suggested_action: String,
    pub level: &'static str,
}

fn issue(code: &'static str, path: &str, msg: &str) -> Issue {
    Issue {
        code,
        message_ja: msg.into(),
        source_path: path.into(),
        recoverable: true,
        suggested_action: String::new(),
        level: "error",
    }
}

#[derive(Serialize)]
pub struct Timeline {
    pub intervals: Vec<Interval>,
    pub resolved: Vec<Value>,
    pub issues: Vec<Issue>,
}

fn actor<'a>(project: &'a Value, id: &str) -> Option<&'a Value> {
    project["actors"]
        .as_array()?
        .iter()
        .find(|a| a["id"].as_str() == Some(id))
}

fn motion_info<'a>(project: &'a Value, a: &Value, motion: &str) -> Option<&'a Value> {
    project["assets"]
        .get(a["source_ref"].as_str()?)?
        .get("armatures")?
        .get(a["armature_name"].as_str()?)?
        .get(motion)
}

pub fn resolve_timeline(project: &Value) -> Timeline {
    let mut out = Timeline {
        intervals: vec![],
        resolved: vec![],
        issues: vec![],
    };
    let Some(sequences) = project["sequences"].as_array() else {
        out.issues
            .push(issue("DATA_SHAPE", "", "sequencesは配列です"));
        return out;
    };
    for seq in sequences {
        resolve_sequence(project, seq, &mut out);
    }
    resolve_markers(project, &mut out);
    out
}

fn duration(
    info: &Value,
    seq: &Value,
    i: usize,
    sid: &str,
    issues: &mut Vec<Issue>,
) -> Option<u64> {
    let Some(mut duration) = info["duration"]
        .as_u64()
        .filter(|d| *d > 0 && *d <= MAX_TICKS)
    else {
        issues.push(issue("MOTION_DURATION", sid, "motion duration不正"));
        return None;
    };
    if info["loop"] == true {
        let Some(n) = seq["loop_ends"][i.to_string()]
            .as_u64()
            .filter(|n| *n > 0 && *n <= MAX_TICKS)
        else {
            issues.push(issue("LOOP_END", sid, "ループ終了Frameが必要"));
            return None;
        };
        duration = n;
    }
    Some(duration)
}

fn resolve_sequence(project: &Value, seq: &Value, out: &mut Timeline) {
    let sid = seq["id"].as_str().unwrap_or("");
    let aid = seq["actor_id"].as_str().unwrap_or("");
    let Some(mut cursor) = seq["start_tick"].as_u64().filter(|v| *v <= MAX_TICKS) else {
        out.issues.push(issue("SEQ_START", sid, "開始Tick不正"));
        return;
    };
    let Some(stages) = seq["stages"].as_array().filter(|s| s.len() <= MAX_STAGES) else {
        out.issues.push(issue("STAGE_SHAPE", sid, "stages形式不正"));
        return;
    };
    let arrays = ["wait_after_ticks", "movement_after", "stage_ids"].map(|key| seq.get(key));
    if arrays.iter().flatten().any(|value| !value.is_array()) {
        out.issues
            .push(issue("STAGE_SHAPE", sid, "関連配列の形式不正"));
        return;
    };
    if arrays
        .iter()
        .flatten()
        .filter_map(|v| v.as_array())
        .any(|values| values.len() != stages.len())
    {
        out.issues
            .push(issue("STAGE_SHAPE", sid, "関連配列の長さ不一致"));
        return;
    }
    let [waits, moves, ids] = arrays;
    let Some(a) = actor(project, aid) else {
        out.issues
            .push(issue("MOTION_MISSING", sid, "Actor参照不正"));
        return;
    };
    let mut position = match stage_world_position(&project["stage_layout"], a) {
        Ok(v) => v,
        Err(e) => {
            out.issues.push(issue("POSITION", sid, &e));
            return;
        }
    };
    for (i, v) in stages.iter().enumerate() {
        let Some(name) = v.as_str() else {
            out.issues
                .push(issue("MOTION_MISSING", sid, "motion名不正"));
            break;
        };
        let Some(info) = motion_info(project, a, name) else {
            out.issues
                .push(issue("MOTION_MISSING", sid, "motion参照不正"));
            break;
        };
        let Some(duration) = duration(info, seq, i, sid, &mut out.issues) else {
            break;
        };
        let Some(gap) = waits
            .map_or(Some(0), |values| values[i].as_u64())
            .filter(|g| *g <= MAX_TICKS && (i + 1 != stages.len() || *g == 0))
        else {
            out.issues.push(issue("STAGE_WAIT", sid, "待機時間不正"));
            break;
        };
        let movement = match parse_movement(moves.map_or(&Value::Null, |values| &values[i])) {
            Ok(m) if i + 1 != stages.len() || m.is_none() => m,
            _ => {
                out.issues.push(issue("MOVE_INVALID", sid, "移動設定不正"));
                break;
            }
        };
        // Travel in ticks = Euclidean distance / speed, rounded up with the editor epsilon.
        let (target, distance, travel) = if let Some(m) = &movement {
            let distance = (m.target[0] - position[0]).hypot(m.target[1] - position[1]);
            (Some(m.target), distance, distance / m.speed)
        } else {
            (None, 0.0, 0.0)
        };
        if !travel.is_finite() || travel > MAX_TICKS as f64 {
            out.issues
                .push(issue("MOVE_DURATION", sid, "移動時間上限超過"));
            break;
        }
        let movement_ticks = if distance > 0.0 {
            (travel - MOVE_EPSILON).ceil().max(1.0) as u64
        } else {
            0
        };
        // The next stage follows both the motion and movement, then the authored wait.
        let end = cursor + duration;
        let move_start = if movement.as_ref().is_some_and(|m| m.start_on_motion_start) {
            cursor
        } else {
            end
        };
        let move_end = move_start + movement_ticks;
        let next = end.max(move_end) + gap;
        if next > MAX_TICKS {
            out.issues
                .push(issue("SEQ_OVERFLOW", sid, "タイムライン上限超過"));
            break;
        }
        out.intervals.push(Interval {
            sequence_id: sid.into(),
            actor_id: aid.into(),
            stage_index: i,
            stage_id: ids
                .and_then(|values| values[i].as_str())
                .unwrap_or("")
                .into(),
            motion: name.into(),
            start_tick: cursor,
            end_tick: end,
            move_start_tick: move_start,
            move_end_tick: move_end,
            movement_start: position,
            movement_target: target,
            movement_ticks,
            wait_after_ticks: gap,
            next_start_tick: next,
        });
        cursor = next;
        if let Some(p) = target {
            position = p;
        }
    }
}

fn resolve_markers(project: &Value, out: &mut Timeline) {
    if let Some(markers) = project["markers"].as_array() {
        for marker in markers {
            let mid = marker["id"].as_str().unwrap_or("");
            let when = &marker["when"];
            let anchor = when["anchor"].as_str();
            if !matches!(anchor, Some("stage_start" | "stage_end")) {
                out.issues
                    .push(issue("MARKER_ANCHOR", mid, "基準Motion不正"));
                continue;
            }
            let sid = when["sequence_id"].as_str().unwrap_or("");
            let index = when["stage_index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok());
            let stage_id = when["stage_id"].as_str().filter(|s| !s.is_empty());
            let stage = out.intervals.iter().rev().find(|s| {
                s.sequence_id == sid
                    && Some(s.stage_index) == index
                    && stage_id.is_none_or(|id| s.stage_id == id)
            });
            let (Some(s), Some(offset)) = (stage, when["offset_ticks"].as_i64()) else {
                out.issues
                    .push(issue("MARKER_STAGE", mid, "基準Motion参照不正"));
                continue;
            };
            let base = if anchor == Some("stage_start") {
                s.start_tick
            } else {
                s.end_tick
            };
            let tick = base as i128 + offset as i128;
            if !(0..=MAX_TICKS as i128).contains(&tick) {
                out.issues
                    .push(issue("MARKER_TIME", mid, "イベント時刻不正"));
                continue;
            }
            out.resolved
                .push(json!({"id":mid,"tick":tick as u64,"marker":marker}));
        }
    }
}

pub fn position_at_tick(
    project: &Value,
    actor_id: &str,
    tick: u64,
    intervals: &[Interval],
) -> Result<[f64; 2]> {
    let a = actor(project, actor_id).ok_or("Actor参照不正")?;
    let mut position = stage_world_position(&project["stage_layout"], a)?;
    for s in intervals.iter().filter(|s| s.actor_id == actor_id) {
        if let Some(target) = s.movement_target {
            if tick < s.move_start_tick {
                break;
            }
            if s.move_end_tick > s.move_start_tick && tick < s.move_end_tick {
                let f = (tick - s.move_start_tick) as f64
                    / (s.move_end_tick - s.move_start_tick) as f64;
                return Ok([
                    s.movement_start[0] + (target[0] - s.movement_start[0]) * f,
                    s.movement_start[1] + (target[1] - s.movement_start[1]) * f,
                ]);
            }
            position = target;
        }
    }
    Ok(position)
}

pub fn relative_when_for_tick(
    intervals: &[Interval],
    tick: u64,
    actor_id: Option<&str>,
) -> Result<Option<Value>> {
    if tick > MAX_TICKS {
        return Err("イベント時刻上限超過".into());
    }
    let selected: Vec<_> = intervals
        .iter()
        .filter(|s| actor_id.is_some_and(|id| s.actor_id == id))
        .collect();
    let choices: Vec<_> = if selected.is_empty() {
        intervals.iter().collect()
    } else {
        selected
    };
    let inside: Vec<_> = choices
        .iter()
        .copied()
        .filter(|s| s.start_tick <= tick && tick < s.end_tick)
        .collect();
    let candidates = if inside.is_empty() { choices } else { inside };
    let nearest = candidates
        .into_iter()
        .flat_map(|s| {
            [
                (s, "stage_start", s.start_tick, 0),
                (s, "stage_end", s.end_tick, 1),
            ]
        })
        .min_by_key(|(s, _, t, rank)| (tick.abs_diff(*t), s.start_tick, *rank));
    Ok(nearest.map(|(s,anchor,t,_)|json!({"anchor":anchor,"sequence_id":s.sequence_id,"stage_index":s.stage_index,"stage_id":s.stage_id,"offset_ticks":tick as i64-t as i64})))
}
