use super::identity::Ids;
use super::schema::{
    action, actor_motion, allowed, arr, arr_mut, find_index, obj, obj_mut, string, CUSTOM, EVENTS,
    MOTIONS, STAGE_FIELDS,
};
use crate::{motion, Result};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub(super) fn check_stage_arrays(s: &mut Value) -> Result<usize> {
    let n = arr(&s["stages"])?.len();
    if !(1..=motion::MAX_STAGES).contains(&n) {
        return Err("Motion数不正".into());
    }
    obj_mut(s)?
        .entry("movement_after")
        .or_insert(json!(vec![Value::Null; n]));
    for k in STAGE_FIELDS {
        if arr(&s[*k])?.len() != n {
            return Err("関連配列の長さ不一致".into());
        }
    }
    Ok(n)
}

pub(super) fn repair(p: &mut Value, s: &Value) -> Result<()> {
    let indices: BTreeMap<&str, usize> = arr(&s["stage_ids"])?
        .iter()
        .enumerate()
        .map(|(i, id)| Ok((string(id)?, i)))
        .collect::<Result<_>>()?;
    for m in arr_mut(&mut p["markers"])? {
        if m["when"]["sequence_id"] == s["id"]
            && allowed(&m["when"]["anchor"], &["stage_start", "stage_end"])
        {
            if let Some(i) = m["when"]["stage_id"]
                .as_str()
                .and_then(|id| indices.get(id))
            {
                m["when"]["stage_index"] = json!(i);
            }
            m["approved"] = json!(false);
        }
    }
    Ok(())
}

fn referenced(p: &Value, s: &Value, removed: &[Value]) -> Result<bool> {
    Ok(arr(&p["markers"])?
        .iter()
        .any(|m| m["when"]["sequence_id"] == s["id"] && removed.contains(&m["when"]["stage_id"])))
}

pub(super) fn finish(s: &mut Value) -> Result<()> {
    *arr_mut(&mut s["wait_after_ticks"])?
        .last_mut()
        .ok_or("空のMotion")? = json!(0);
    *arr_mut(&mut s["movement_after"])?
        .last_mut()
        .ok_or("空のMotion")? = Value::Null;
    s["approved"] = json!(false);
    Ok(())
}

pub(super) fn motion_edit(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
    match op {
        "origins" => {
            let d = motion::default_stage_parameters();
            obj(&p["stage_layout"]["parameters"])?;
            for k in ["ally_origin", "enemy_origin"] {
                p["stage_layout"]["parameters"][k] = d[k].clone();
            }
            p["stage_layout"]["status"] = json!("unverified");
            p["stage_layout"]["note"] =
                json!("敵＝画面左奥、味方＝画面右手前の仮配置に変更。原作実測値ではありません。");
        }
        "new_actor" => {
            let asset = string(&v["asset_id"])?;
            let arm = string(&v["armature"])?;
            let team = v["team"].as_str().unwrap_or("ally");
            let role = v["role"].as_str().unwrap_or("attacker");
            if !["ally", "enemy"].contains(&team)
                || p["assets"][asset]["armatures"].get(arm).is_none()
            {
                return Err("Actorの素材または陣営不正".into());
            }
            let path = p["assets"][asset]["relative_path"].as_str().unwrap_or("");
            let name = path.rsplit('/').next().unwrap_or("");
            let stem = name.rsplit_once('.').map_or(name, |(a, _)| a);
            let stem = stem
                .rsplit_once('(')
                .filter(|(_, b)| {
                    b.strip_suffix(')')
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|x| x.is_ascii_digit()))
                })
                .map_or(stem, |(a, _)| a);
            let orientation = if stem.to_ascii_lowercase().ends_with("_r") {
                "right"
            } else {
                "left"
            };
            arr_mut(&mut p["actors"])?.push(json!({"id":ids.take()?,"label":format!("{} {role}",if team=="ally"{"味方"}else{"敵"}),"role":role,"team":team,"formation_slot":1,"source_ref":asset,"armature_name":arm,"orientation":orientation,"offset":[0.0,0.0],"scale":1.0,"anchor":[0.5,1.0]}));
        }
        "new_sequence" => {
            let aid = string(&v["actor_id"])?;
            let a = string(&v["action"])?;
            let motions = if a == CUSTOM {
                vec![json!(actor_motion(p, aid)?
                    .keys()
                    .next()
                    .ok_or("再生可能Motionなし")?)]
            } else {
                find_index(&p["actors"], aid)?;
                action(a).ok_or("action不正")?
            };
            let index = arr(&p["sequences"])?
                .iter()
                .position(|s| s["actor_id"] == aid);
            if let Some(i) = index {
                let mut s = p["sequences"][i].clone();
                if a == CUSTOM {
                    s["action"] = json!(CUSTOM);
                    s["approved"] = json!(false);
                    p["sequences"][i] = s;
                    return Ok(());
                }
                check_stage_arrays(&mut s)?;
                let n = motions.len();
                let mut old = arr(&s["stage_ids"])?.clone();
                if referenced(p, &s, old.get(n..).unwrap_or(&[]))? {
                    return Err("削除対象のMotionに参照があります".into());
                }
                old.truncate(n);
                while old.len() < n {
                    old.push(json!(ids.take()?));
                }
                for (k, default) in [
                    ("wait_after_ticks", json!(0)),
                    ("movement_after", Value::Null),
                ] {
                    arr_mut(&mut s[k])?.resize(n, default);
                }
                s["stages"] = json!(motions);
                s["stage_ids"] = json!(old);
                s["action"] = json!(a);
                s["loop_ends"] = json!({});
                finish(&mut s)?;
                repair(p, &s)?;
                p["sequences"][i] = s;
            } else {
                let n = motions.len();
                arr_mut(&mut p["sequences"])?.push(json!({"id":ids.take()?,"actor_id":aid,"action":a,"start_tick":0,"stages":motions,"stage_ids":ids.many(n)?,"wait_after_ticks":vec![0;n],"movement_after":vec![Value::Null;n],"loop_ends":{},"approved":false}));
            }
        }
        "new_marker" => {
            let kind = v["kind"].as_str().unwrap_or("hit_visual");
            if !EVENTS.contains(&kind) {
                return Err("Marker種類不正".into());
            }
            let tick = v["tick"].as_u64().ok_or("時刻不正")?;
            let timeline = motion::resolve_timeline(p);
            let when =
                motion::relative_when_for_tick(&timeline.intervals, tick, v["actor_id"].as_str())?
                    .ok_or("Motion Sequenceが必要")?;
            arr_mut(&mut p["markers"])?.push(json!({"id":ids.take()?,"type":kind,"actor_id":v["actor_id"],"track":kind,"label":kind,"when":when,"evidence_status":"unverified","approved":false,"note":"","settings":{}}));
        }
        "reorder_stage" | "insert_stage" | "remove_stage" | "set_wait" | "set_movement" => {
            let i = find_index(&p["sequences"], string(&v["sequence_id"])?)?;
            let mut s = p["sequences"][i].clone();
            let n = check_stage_arrays(&mut s)?;
            let index = |k: &str| -> Result<usize> {
                v[k].as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("Motion位置不正".into())
            };
            if matches!(op, "set_wait" | "set_movement") {
                let at = index("index")?;
                if at >= n - 1 {
                    return Err("末尾のMotionに待機または移動は設定できません".into());
                }
                if op == "set_wait" {
                    let t = v["ticks"]
                        .as_u64()
                        .filter(|t| *t <= motion::MAX_TICKS)
                        .ok_or("待機時間不正")?;
                    s["wait_after_ticks"][at] = json!(t);
                } else {
                    motion::parse_movement(&v["movement"])?;
                    s["movement_after"][at] = v["movement"].clone();
                }
                s["approved"] = json!(false);
                p["sequences"][i] = s;
                return Ok(());
            }
            if s["action"] != CUSTOM {
                return Err("自由編集Sequenceが必要です".into());
            }
            let mut loops = BTreeMap::new();
            for (j, id) in arr(&s["stage_ids"])?.iter().enumerate() {
                if let Some(val) = s["loop_ends"].get(j.to_string()).filter(|x| !x.is_null()) {
                    loops.insert(string(id)?.to_owned(), val.clone());
                }
            }
            match op {
                "reorder_stage" => {
                    let from = index("source_index")?;
                    let to = index("target_index")?;
                    if from >= n || to >= n {
                        return Err("Motion位置不正".into());
                    }
                    if from == to {
                        return Ok(());
                    }
                    for k in STAGE_FIELDS {
                        let row = arr_mut(&mut s[*k])?;
                        let x = row.remove(from);
                        row.insert(to, x);
                    }
                }
                "insert_stage" => {
                    let at = if v["index"].is_null() {
                        n
                    } else {
                        index("index")?
                    };
                    let m = string(&v["motion"])?;
                    if at > n || n >= motion::MAX_STAGES || !MOTIONS.contains(&m) {
                        return Err("追加Motion不正".into());
                    }
                    if let Some(aid) = s["actor_id"].as_str().filter(|s| !s.is_empty()) {
                        if !actor_motion(p, aid)?.contains_key(m) {
                            return Err("ActorにMotionがありません".into());
                        }
                    }
                    for (k, value) in [
                        ("stages", json!(m)),
                        ("stage_ids", json!(ids.take()?)),
                        ("wait_after_ticks", json!(0)),
                        ("movement_after", Value::Null),
                    ] {
                        arr_mut(&mut s[k])?.insert(at, value);
                    }
                }
                _ => {
                    let at = index("index")?;
                    if n <= 1 || at >= n || referenced(p, &s, &[s["stage_ids"][at].clone()])? {
                        return Err("削除対象Motion不正または参照あり".into());
                    }
                    for k in STAGE_FIELDS {
                        arr_mut(&mut s[*k])?.remove(at);
                    }
                }
            }
            let new_loops: Map<String, Value> = arr(&s["stage_ids"])?
                .iter()
                .enumerate()
                .filter_map(|(i, id)| loops.get(id.as_str()?).map(|v| (i.to_string(), v.clone())))
                .collect();
            s["loop_ends"] = Value::Object(new_loops);
            finish(&mut s)?;
            repair(p, &s)?;
            p["sequences"][i] = s;
        }
        _ => return Err("Motion編集操作不正".into()),
    }
    Ok(())
}
