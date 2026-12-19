//! Battle motion timing authoring, separate from Scene sprite/pose sampling.
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
pub const TICKS_PER_SECOND: u64 = 60;
pub const MAX_TICKS: u64 = 60 * 60 * 60 * 12;
pub const MAX_STAGES: usize = 64;
pub const MAX_PROJECT_BYTES: usize = 12 * 1024 * 1024;
pub const DEFAULT_ALLY_ORIGIN: [f64; 2] = [525.0, 325.0];
pub const DEFAULT_ENEMY_ORIGIN: [f64; 2] = [275.0, 155.0];
pub const DEFAULT_BASIS_X: [f64; 2] = [57.0, 19.0];
pub const DEFAULT_BASIS_Y: [f64; 2] = [-57.0, 19.0];
pub(super) const MAX_TARGET: f64 = 100_000.0;
pub(super) const MAX_SPEED: f64 = 10_000.0;
const MOVE_EPSILON: f64 = 1e-9;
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
        let sid = seq["id"].as_str().unwrap_or("");
        let aid = seq["actor_id"].as_str().unwrap_or("");
        let Some(mut cursor) = seq["start_tick"].as_u64().filter(|v| *v <= MAX_TICKS) else {
            out.issues.push(issue("SEQ_START", sid, "開始Tick不正"));
            continue;
        };
        let Some(stages) = seq["stages"].as_array().filter(|s| s.len() <= MAX_STAGES) else {
            out.issues.push(issue("STAGE_SHAPE", sid, "stages形式不正"));
            continue;
        };
        let defaults_wait = vec![json!(0); stages.len()];
        let defaults_moves = vec![Value::Null; stages.len()];
        let defaults_ids = vec![json!(""); stages.len()];
        let arrays = (
            if seq.get("wait_after_ticks").is_some() {
                seq["wait_after_ticks"].as_array()
            } else {
                Some(&defaults_wait)
            },
            if seq.get("movement_after").is_some() {
                seq["movement_after"].as_array()
            } else {
                Some(&defaults_moves)
            },
            if seq.get("stage_ids").is_some() {
                seq["stage_ids"].as_array()
            } else {
                Some(&defaults_ids)
            },
        );
        let (Some(waits), Some(moves), Some(ids)) = arrays else {
            out.issues
                .push(issue("STAGE_SHAPE", sid, "関連配列の形式不正"));
            continue;
        };
        if [waits, moves, ids].iter().any(|s| s.len() != stages.len()) {
            out.issues
                .push(issue("STAGE_SHAPE", sid, "関連配列の長さ不一致"));
            continue;
        }
        let Some(a) = actor(project, aid) else {
            out.issues
                .push(issue("MOTION_MISSING", sid, "Actor参照不正"));
            continue;
        };
        let mut position = match stage_world_position(&project["stage_layout"], a) {
            Ok(v) => v,
            Err(e) => {
                out.issues.push(issue("POSITION", sid, &e));
                continue;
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
            let Some(mut duration) = info["duration"]
                .as_u64()
                .filter(|d| *d > 0 && *d <= MAX_TICKS)
            else {
                out.issues
                    .push(issue("MOTION_DURATION", sid, "motion duration不正"));
                break;
            };
            if info["loop"] == true {
                let Some(n) = seq["loop_ends"][i.to_string()]
                    .as_u64()
                    .filter(|n| *n > 0 && *n <= MAX_TICKS)
                else {
                    out.issues
                        .push(issue("LOOP_END", sid, "ループ終了Frameが必要"));
                    break;
                };
                duration = n;
            }
            let Some(gap) = waits[i]
                .as_u64()
                .filter(|g| *g <= MAX_TICKS && (i + 1 != stages.len() || *g == 0))
            else {
                out.issues.push(issue("STAGE_WAIT", sid, "待機時間不正"));
                break;
            };
            let movement = match parse_movement(&moves[i]) {
                Ok(m) if i + 1 != stages.len() || m.is_none() => m,
                _ => {
                    out.issues.push(issue("MOVE_INVALID", sid, "移動設定不正"));
                    break;
                }
            };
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
                stage_id: ids[i].as_str().unwrap_or("").into(),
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
    out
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

const EDITABLE_FIELDS: [&str; 8] = [
    "action",
    "start_tick",
    "stages",
    "stage_ids",
    "wait_after_ticks",
    "movement_after",
    "loop_ends",
    "approved",
];
pub fn merge_patch(source: &Value, patch: &Value) -> Result<Value> {
    let mut result = source.as_object().ok_or("Preset形式不正")?.clone();
    for (k, change) in patch.as_object().ok_or("Preset patch不正")? {
        if change.is_null() {
            result.remove(k);
        } else if change.is_object() && result.get(k).is_some_and(Value::is_object) {
            let updated = merge_patch(result.get(k).ok_or("Preset key不正")?, change)?;
            result.insert(k.clone(), updated);
        } else {
            result.insert(k.clone(), change.clone());
        }
    }
    Ok(Value::Object(result))
}
/// Base library must be initialized by caller; no mutation of project or generated IDs.
pub fn effective_preset(project: &Value, key: &str, character_id: Option<&str>) -> Result<Value> {
    let base = project["base_presets"]
        .get(key)
        .and_then(Value::as_object)
        .ok_or("共通Presetなし")?;
    let stages = base
        .get("stages")
        .and_then(Value::as_array)
        .ok_or("Preset stages不正")?;
    if stages.len() > MAX_STAGES {
        return Err("Preset stage数上限超過".into());
    }
    let mut seq = serde_json::Map::new();
    for k in std::iter::once("id").chain(EDITABLE_FIELDS) {
        seq.insert(
            k.into(),
            base.get(k)
                .cloned()
                .unwrap_or_else(|| json!(vec![Value::Null; stages.len()])),
        );
    }
    let mut events = base
        .get("markers")
        .and_then(Value::as_array)
        .ok_or("Preset markers不正")?
        .clone();
    if let Some(id) = character_id.filter(|s| !s.is_empty()) {
        if id.len() > 96
            || !id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
        {
            return Err("character_id不正".into());
        }
        let over = &project["character_overrides"][id][key];
        if let Some(overrides) = over["motion_override"].as_object() {
            for k in EDITABLE_FIELDS {
                if let Some(v) = overrides.get(k) {
                    seq.insert(k.into(), v.clone());
                }
            }
        }
        let mut changed = vec![];
        for event in events {
            let id = event["id"].as_str().ok_or("marker ID不正")?;
            if let Some(patch) = over["event_overrides"].get(id) {
                if patch.is_null() {
                    continue;
                }
                let mut item = merge_patch(&event, patch)?;
                item["id"] = json!(id);
                changed.push(item);
            } else {
                changed.push(event);
            }
        }
        if let Some(added) = over["added_events"].as_array() {
            changed.extend(added.iter().cloned());
        }
        events = changed;
    }
    let indices = seq
        .get("stage_ids")
        .and_then(Value::as_array)
        .ok_or("stage_ids不正")?;
    for e in &mut events {
        let index = e["when"]["stage_id"]
            .as_str()
            .and_then(|id| indices.iter().position(|x| x.as_str() == Some(id)));
        if let Some(i) = index {
            if let Some(w) = e.get_mut("when").and_then(Value::as_object_mut) {
                w.insert("stage_index".into(), json!(i));
            }
        }
    }
    Ok(json!({"sequence":seq,"markers":events}))
}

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
