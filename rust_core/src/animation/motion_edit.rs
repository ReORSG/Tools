//! Pure motion/preset editing. IDs are supplied by the host, never generated from time.
mod fields;
use crate::{motion, Result};
pub(crate) use fields::{preview_change, Input};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
pub const MOTIONS: &[&str] = &[
    "attack",
    "attack2",
    "attack_in",
    "attack_out",
    "damage",
    "dead",
    "def_damage",
    "def_wait",
    "entry",
    "escape",
    "flatline",
    "landing",
    "run",
    "skill_all",
    "skill_in",
    "skill_out",
    "wait",
    "win",
];
pub const EVENTS: &[&str] = &[
    "hit_visual",
    "damage_number",
    "reaction_motion",
    "movement_start",
    "movement_end",
    "cutin_show",
    "cutin_hide",
    "particle_show",
    "particle_hide",
    "voice_request",
    "se_request",
    "camera_shake",
    "annotation",
];
const FIELDS: &[&str] = &[
    "action",
    "start_tick",
    "stages",
    "stage_ids",
    "wait_after_ticks",
    "movement_after",
    "loop_ends",
    "approved",
];
const STAGE_FIELDS: &[&str] = &["stages", "stage_ids", "wait_after_ticks", "movement_after"];
const CUSTOM: &str = "custom_sequence";
fn obj(v: &Value) -> Result<&Map<String, Value>> {
    v.as_object().ok_or("オブジェクトが必要".into())
}
fn obj_mut(v: &mut Value) -> Result<&mut Map<String, Value>> {
    v.as_object_mut().ok_or("オブジェクトが必要".into())
}
fn arr(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or("配列が必要".into())
}
fn arr_mut(v: &mut Value) -> Result<&mut Vec<Value>> {
    v.as_array_mut().ok_or("配列が必要".into())
}
fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or("文字列が必要".into())
}
fn allowed(v: &Value, choices: &[&str]) -> bool {
    v.as_str().is_some_and(|s| choices.contains(&s))
}
fn action(a: &str) -> Option<Vec<Value>> {
    match a {
        "normal_attack" => Some(vec![
            json!("attack_in"),
            json!("attack"),
            json!("attack_out"),
        ]),
        "special_attack" => Some(vec![
            json!("attack_in"),
            json!("attack2"),
            json!("attack_out"),
        ]),
        _ => None,
    }
}
fn valid_name(s: &str) -> bool {
    s.len() <= 96
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
}
fn find_index(v: &Value, id: &str) -> Result<usize> {
    arr(v)?
        .iter()
        .position(|x| x["id"] == id)
        .ok_or("識別子が見つかりません".into())
}
fn actor_motion<'a>(p: &'a Value, id: &str) -> Result<&'a Map<String, Value>> {
    let actor = &p["actors"][find_index(&p["actors"], id)?];
    obj(&p["assets"][string(&actor["source_ref"])?]["armatures"][string(&actor["armature_name"])?])
}
struct Ids {
    values: VecDeque<String>,
    used: BTreeSet<String>,
}
impl Ids {
    fn new(project: &Value, ids: Vec<String>) -> Self {
        fn collect(v: &Value, out: &mut BTreeSet<String>) {
            match v {
                Value::Object(o) => {
                    for (k, v) in o {
                        if k == "id" || k == "stage_ids" {
                            if let Some(s) = v.as_str() {
                                out.insert(s.into());
                            }
                            if let Some(a) = v.as_array() {
                                for x in a {
                                    if let Some(s) = x.as_str() {
                                        out.insert(s.into());
                                    }
                                }
                            }
                        }
                        collect(v, out);
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        collect(x, out)
                    }
                }
                _ => {}
            }
        }
        let mut used = BTreeSet::new();
        collect(project, &mut used);
        Self {
            values: ids.into(),
            used,
        }
    }
    fn take(&mut self) -> Result<String> {
        let id = self.values.pop_front().ok_or("新規IDが不足しています")?;
        if !valid_name(&id) || !self.used.insert(id.clone()) {
            return Err("新規IDが不正または重複".into());
        }
        Ok(id)
    }
    fn many(&mut self, n: usize) -> Result<Vec<String>> {
        (0..n).map(|_| self.take()).collect()
    }
}
fn ensure(p: &mut Value, ids: &mut Ids) -> Result<()> {
    let o = obj_mut(p)?;
    if !o.contains_key("base_presets") {
        let mut bases = Map::new();
        for key in ["normal_attack", "special_attack"] {
            let stages = action(key).ok_or("action不正")?;
            let n = stages.len();
            bases.insert(key.into(),json!({"id":format!("preset_{key}"),"action":key,"start_tick":0,"stages":stages,"stage_ids":ids.many(n)?,"wait_after_ticks":vec![0;n],"movement_after":vec![Value::Null;n],"loop_ends":{},"approved":false,"markers":[]}));
        }
        o.insert("base_presets".into(), Value::Object(bases));
    }
    for base in obj_mut(o.get_mut("base_presets").ok_or("base_presetsなし")?)?.values_mut() {
        let n = arr(&base["stages"])?.len();
        obj_mut(base)?
            .entry("movement_after")
            .or_insert(json!(vec![Value::Null; n]));
    }
    o.entry("character_overrides").or_insert(json!({}));
    let e = obj_mut(o.entry("editor").or_insert(json!({})))?;
    for (k, v) in [
        ("preset_key", "normal_attack"),
        ("edit_scope", "base"),
        ("character_id", ""),
        ("preview_actor_id", ""),
    ] {
        e.entry(k).or_insert(json!(v));
    }
    Ok(())
}
pub fn new_project(ids: Vec<String>) -> Result<Value> {
    let mut p = json!({"schema_version":1,"kind":"battle_motion_timing_project","timebase":{"ticks_per_second":60},"assets":{},"actors":[],"sequences":[],"markers":[],"stage_layout":{"status":"unverified","parameters":motion::default_stage_parameters(),"note":"敵＝画面左奥、味方＝画面右手前の初期仮配置。原作の測定値ではありません。"},"source_evidence":{"notes":"未検証。元Viewerとの一致検証は未実施。"},"editor":{"zoom":8.0,"reference_path":"","snap":1}});
    let mut id = Ids::new(&p, ids);
    ensure(&mut p, &mut id)?;
    Ok(p)
}
fn check_stage_arrays(s: &mut Value) -> Result<usize> {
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
fn repair(p: &mut Value, s: &Value) -> Result<()> {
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
fn finish(s: &mut Value) -> Result<()> {
    *arr_mut(&mut s["wait_after_ticks"])?
        .last_mut()
        .ok_or("空のMotion")? = json!(0);
    *arr_mut(&mut s["movement_after"])?
        .last_mut()
        .ok_or("空のMotion")? = Value::Null;
    s["approved"] = json!(false);
    Ok(())
}
fn motion_edit(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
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
fn diff(a: &Value, b: &Value) -> Result<Value> {
    let (a, b) = (obj(a)?, obj(b)?);
    let mut out = Map::new();
    for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        match (a.get(k), b.get(k)) {
            (_, None) => {
                out.insert(k.clone(), Value::Null);
            }
            (None, Some(v)) => {
                out.insert(k.clone(), v.clone());
            }
            (Some(x), Some(y)) if x != y => {
                let d = if x.is_object() && y.is_object() {
                    diff(x, y)?
                } else {
                    y.clone()
                };
                out.insert(k.clone(), d);
            }
            _ => {}
        }
    }
    Ok(Value::Object(out))
}
fn marker_store(p: &Value, m: &Value, preview: &Value) -> Result<Value> {
    let mut m = m.clone();
    let id = obj_mut(&mut m)?.remove("actor_id").unwrap_or(Value::Null);
    let role = if &id != preview {
        arr(&p["actors"])?
            .iter()
            .find(|a| a["id"] == id)
            .map(|a| a["role"].as_str().unwrap_or("defender"))
            .unwrap_or(m["target_role"].as_str().unwrap_or("attacker"))
    } else {
        m["target_role"].as_str().unwrap_or("attacker")
    };
    let role = role.to_owned();
    m["target_role"] = json!(role);
    Ok(m)
}
fn preset_edit(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
    if op == "storage" {
        p["sequences"] = json!([]);
        p["markers"] = json!([]);
        return Ok(());
    }
    ensure(p, ids)?;
    match op {
        "ensure_library" => {}
        "add_preset" => {
            let key = string(&v["key"])?;
            let source = v["clone_from"].as_str().unwrap_or("normal_attack");
            if !valid_name(key) || p["base_presets"].get(key).is_some() {
                return Err("Preset名不正または重複".into());
            }
            let mut preset = p["base_presets"].get(source).ok_or("複製元なし")?.clone();
            let new_id = format!("preset_{key}_{}", ids.take()?);
            preset["id"] = json!(new_id);
            preset["action"] = json!(CUSTOM);
            let old = arr(&preset["stage_ids"])?.clone();
            let new = ids.many(old.len())?;
            let mapping: BTreeMap<_, _> = old
                .iter()
                .zip(&new)
                .map(|(a, b)| Ok((string(a)?, b.clone())))
                .collect::<Result<_>>()?;
            preset["stage_ids"] = json!(new);
            for m in arr_mut(&mut preset["markers"])? {
                m["id"] = json!(ids.take()?);
                m["when"]["sequence_id"] = json!(new_id);
                if let Some(id) = m["when"]["stage_id"].as_str().and_then(|s| mapping.get(s)) {
                    m["when"]["stage_id"] = json!(id);
                }
            }
            preset["approved"] = json!(false);
            p["base_presets"][key] = preset;
        }
        "activate_preview" => {
            let key = string(&v["key"])?;
            let cid = v["character_id"].as_str().filter(|s| !s.is_empty());
            let eff = motion::effective_preset(p, key, cid)?;
            let actors = arr(&p["actors"])?;
            let preview = v["preview_actor_id"]
                .as_str()
                .or_else(|| {
                    p["editor"]["preview_actor_id"]
                        .as_str()
                        .filter(|s| !s.is_empty() && actors.iter().any(|a| a["id"] == *s))
                })
                .or_else(|| {
                    actors
                        .iter()
                        .find(|a| a["role"] == "attacker")
                        .or_else(|| actors.first())
                        .and_then(|a| a["id"].as_str())
                })
                .map(str::to_owned);
            let mut seq = eff["sequence"].clone();
            seq["actor_id"] = json!(preview.as_deref().unwrap_or(""));
            let mut events = arr(&eff["markers"])?.clone();
            for m in &mut events {
                let role = m["target_role"].as_str().unwrap_or("attacker");
                m["actor_id"] = if role == "attacker" {
                    json!(preview)
                } else {
                    actors
                        .iter()
                        .find(|a| a["role"] == role)
                        .map(|a| a["id"].clone())
                        .unwrap_or(Value::Null)
                };
            }
            p["editor"]["preset_key"] = json!(key);
            p["editor"]["edit_scope"] = json!(if cid.is_some() { "override" } else { "base" });
            p["editor"]["character_id"] = json!(cid.unwrap_or(""));
            p["editor"]["preview_actor_id"] = json!(preview.unwrap_or_default());
            p["sequences"] = json!([seq]);
            p["markers"] = json!(events);
        }
        "commit_preview" => {
            let Some(seq) = arr(&p["sequences"])?.first() else {
                return Ok(());
            };
            let key = string(&p["editor"]["preset_key"])?.to_owned();
            let base = p["base_presets"]
                .get(&key)
                .ok_or("Base Presetがありません")?
                .clone();
            if seq["id"] != base["id"] {
                return Err("Sequence ID不一致".into());
            }
            let n = arr(&seq["stages"])?.len();
            let updated: Map<String, Value> = FIELDS
                .iter()
                .map(|k| {
                    (
                        (*k).into(),
                        seq.get(*k).cloned().unwrap_or(json!(vec![Value::Null; n])),
                    )
                })
                .collect();
            let events: Vec<Value> = arr(&p["markers"])?
                .iter()
                .map(|m| marker_store(p, m, &seq["actor_id"]))
                .collect::<Result<_>>()?;
            if p["editor"]["edit_scope"] == "base" {
                let b = obj_mut(&mut p["base_presets"][key.as_str()])?;
                b.extend(updated);
                b.insert("markers".into(), json!(events));
                return Ok(());
            }
            let cid = string(&p["editor"]["character_id"])?.to_owned();
            if !valid_name(&cid) {
                return Err("Character ID不正".into());
            }
            let original: BTreeMap<&str, &Value> = arr(&base["markers"])?
                .iter()
                .map(|e| Ok((string(&e["id"])?, e)))
                .collect::<Result<_>>()?;
            let edited: BTreeMap<&str, &Value> = events
                .iter()
                .map(|e| Ok((string(&e["id"])?, e)))
                .collect::<Result<_>>()?;
            let mut patches = Map::new();
            for (id, e) in &original {
                match edited.get(id) {
                    None => {
                        patches.insert((*id).into(), Value::Null);
                    }
                    Some(x) if x != e => {
                        patches.insert((*id).into(), diff(e, x)?);
                    }
                    _ => {}
                }
            }
            let added: Vec<_> = events
                .iter()
                .filter(|e| {
                    e["id"]
                        .as_str()
                        .is_some_and(|id| !original.contains_key(id))
                })
                .cloned()
                .collect();
            let seq_diff: Map<_, _> = updated
                .into_iter()
                .filter(|(k, v)| base.get(k) != Some(v))
                .collect();
            let mut result = Map::new();
            if !seq_diff.is_empty() {
                result.insert("motion_override".into(), Value::Object(seq_diff));
            }
            if !patches.is_empty() {
                result.insert("event_overrides".into(), Value::Object(patches));
            }
            if !added.is_empty() {
                result.insert("added_events".into(), json!(added));
            }
            let over = obj_mut(&mut p["character_overrides"])?;
            let by = obj_mut(over.entry(cid.clone()).or_insert(json!({})))?;
            if result.is_empty() {
                by.remove(&key);
            } else {
                by.insert(key, Value::Object(result));
            }
            if by.is_empty() {
                over.remove(&cid);
            }
        }
        "storage" => {
            p["sequences"] = json!([]);
            p["markers"] = json!([]);
        }
        _ => return Err("Preset操作不正".into()),
    }
    Ok(())
}
pub fn preview_repair(sequence: &Value, markers: &Value) -> Result<Value> {
    let mut sequence = sequence.clone();
    check_stage_arrays(&mut sequence)?;
    finish_preview(sequence, markers.clone())
}

fn finish_preview(mut sequence: Value, markers: Value) -> Result<Value> {
    finish(&mut sequence)?;
    let mut project = Value::Object(Map::from_iter([("markers".into(), markers)]));
    repair(&mut project, &sequence)?;
    Ok(Value::Object(Map::from_iter([
        ("sequence".into(), sequence),
        ("markers".into(), project["markers"].take()),
    ])))
}

pub fn preview_layout(parameters: &Value) -> Result<Value> {
    let object = obj(parameters)?;
    let defaults = motion::default_stage_parameters();
    if object.len() != obj(&defaults)?.len() || object.keys().any(|k| defaults.get(k).is_none()) {
        return Err("Invalid Stage parameter fields".into());
    }
    for key in [
        "ally_origin",
        "enemy_origin",
        "basis_x",
        "basis_y",
        "foot_anchor",
        "viewport_size",
    ] {
        if parameters[key].as_array().is_none_or(|values| {
            values.len() != 2
                || values.iter().any(|value| {
                    value
                        .as_f64()
                        .is_none_or(|n| !n.is_finite() || n.abs() >= 100000.0)
                })
        }) {
            return Err(format!("{key}: two finite coordinates required"));
        }
    }
    if parameters["viewport_size"].as_array().is_none_or(|values| {
        values.iter().any(|value| {
            value
                .as_f64()
                .is_none_or(|n| !(200.0..=8192.0).contains(&n))
        })
    }) || parameters["global_scale"]
        .as_f64()
        .is_none_or(|n| !(0.0 < n && n <= 10.0))
    {
        return Err("Invalid viewport size or scale".into());
    }
    Ok(
        json!({"status":"unverified","parameters":parameters,"note":"\u{30d7}\u{30ec}\u{30d3}\u{30e5}\u{30fc}\u{7528}\u{306e}\u{624b}\u{52d5}\u{8abf}\u{6574}\u{5024}\u{3002}\u{539f}\u{4f5c}\u{5b9f}\u{6e2c}\u{5024}\u{3067}\u{306f}\u{3042}\u{308a}\u{307e}\u{305b}\u{3093}\u{3002}"}),
    )
}

pub fn summary(project: &Value, key: &str, character_id: &str) -> Result<Value> {
    let bases = obj(&project["base_presets"])?;
    let key = if bases.contains_key(key) {
        key
    } else {
        bases.keys().next().ok_or("No presets")?
    };
    let effective = motion::effective_preset(project, key, Some(character_id))?;
    let character_ids: BTreeSet<_> = obj(&project["character_overrides"])?.keys().collect();
    Ok(
        json!({"project":{"schema_version":project["schema_version"],"kind":project["kind"]},
        "key":key,"character_id":character_id,"keys":bases.keys().collect::<Vec<_>>(),
        "character_ids":character_ids,"sequence":effective["sequence"],"markers":effective["markers"],
        "issues":validate_library(project,false)?,"stage_layout":project["stage_layout"]}),
    )
}

fn edit_library(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
    let key = string(&v["key"])?;
    let cid = string(&v["character_id"])?;
    let effective = motion::effective_preset(p, key, Some(cid))?;
    if op == "update_library" {
        let seq = obj(&v["sequence"])?;
        let markers = arr(&v["markers"])?;
        if seq.get("id") != effective["sequence"].get("id")
            || markers.len() > 2000
            || arr(&v["sequence"]["stages"])?.len() > motion::MAX_STAGES
        {
            return Err("Invalid sequence identity or size".into());
        }
        preset_edit(p, "activate_preview", v, ids)?;
        let updated = obj_mut(&mut p["sequences"][0])?;
        for field in FIELDS.iter().filter(|f| **f != "approved") {
            if let Some(value) = seq.get(*field) {
                updated.insert((*field).into(), value.clone());
            }
        }
        updated.insert("approved".into(), json!(false));
        let mut markers = markers.clone();
        for marker in &mut markers {
            let marker = obj_mut(marker)?;
            marker.insert("approved".into(), json!(false));
            marker
                .entry("evidence_status")
                .or_insert(json!("unverified"));
            marker.entry("target_role").or_insert(json!("attacker"));
        }
        p["markers"] = json!(markers);
        preset_edit(p, "commit_preview", v, ids)?;
    } else {
        let note = string(&v["note"])?;
        if note.chars().count() > 2000 {
            return Err("Adoption note exceeds 2000 characters".into());
        }
        if cid.is_empty() {
            let base = obj_mut(&mut p["base_presets"][key])?;
            base.insert("approved".into(), json!(true));
            approve_markers(base.get_mut("markers").ok_or("Missing markers")?)?;
        } else {
            preset_edit(p, "activate_preview", v, ids)?;
            p["sequences"][0]["approved"] = json!(true);
            approve_markers(&mut p["markers"])?;
            preset_edit(p, "commit_preview", v, ids)?;
        }
        let evidence = obj_mut(
            p.as_object_mut()
                .ok_or("Invalid project")?
                .entry("source_evidence")
                .or_insert(json!({})),
        )?;
        arr_mut(evidence.entry("adoption_notes").or_insert(json!([])))?.push(
            json!({"preset_key":key,"character_id":cid,"note":note,"status":"adopted_by_user"}),
        );
    }
    let issues = validate_library(p, false)?;
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    Ok(())
}

fn approve_markers(markers: &mut Value) -> Result<()> {
    for marker in arr_mut(markers)? {
        let marker = obj_mut(marker)?;
        marker.insert("approved".into(), json!(true));
        if marker.get("type") != Some(&json!("annotation")) {
            marker.insert("evidence_status".into(), json!("adopted"));
        }
    }
    Ok(())
}

/// Transactional: an error returns no partially modified project.
pub fn edit(project: &Value, op: &str, input: &Value, new_ids: Vec<String>) -> Result<Value> {
    obj(project)?;
    let mut p = project.clone();
    let mut ids = Ids::new(project, new_ids);
    if [
        "ensure_library",
        "add_preset",
        "activate_preview",
        "commit_preview",
        "storage",
    ]
    .contains(&op)
    {
        preset_edit(&mut p, op, input, &mut ids)?;
    } else if ["update_library", "approve_library"].contains(&op) {
        edit_library(&mut p, op, input, &mut ids)?;
    } else {
        motion_edit(&mut p, op, input, &mut ids)?;
    }
    Ok(p)
}
fn validate_effective(s: &Value, events: &Value, ctx: &str, export: bool) -> Vec<String> {
    let mut issues = Vec::new();
    let mut add = |x: &str| issues.push(format!("{ctx}: {x}"));
    let stages = s["stages"].as_array();
    let n = stages.map_or(0, Vec::len);
    if !(1..=motion::MAX_STAGES).contains(&n)
        || !stages.is_some_and(|a| a.iter().all(|v| allowed(v, MOTIONS)))
    {
        add("Motion名または件数不正");
    }
    let ids = s["stage_ids"].as_array();
    if !ids.is_some_and(|a| {
        a.len() == n
            && a.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty()))
            && a.iter()
                .filter_map(Value::as_str)
                .collect::<BTreeSet<_>>()
                .len()
                == n
    }) {
        add("Motion ID不正");
    }
    if !s["wait_after_ticks"].as_array().is_some_and(|a| {
        a.len() == n && a.iter().all(|v| v.as_u64().is_some()) && a.last() == Some(&json!(0))
    }) {
        add("待機時間不正");
    }
    if s.get("movement_after").is_some()
        && !s["movement_after"].as_array().is_some_and(|a| {
            a.len() == n
                && a.iter().all(|v| motion::parse_movement(v).is_ok())
                && a.last() == Some(&Value::Null)
        })
    {
        add("移動設定不正");
    }
    match s["action"].as_str() {
        Some(CUSTOM) => {}
        Some(a) if action(a).as_ref() == stages => {}
        _ => add("Sequence種類または固定順序不正"),
    }
    if export && s["approved"] != true {
        add("Sequence未承認");
    }
    let mut seen = BTreeSet::new();
    if let Some(events) = events.as_array() {
        for e in events {
            let id = e["id"].as_str().unwrap_or("");
            if id.is_empty() || !seen.insert(id) {
                add("イベントID重複または欠落");
            }
            let w = &e["when"];
            if !allowed(&e["type"], EVENTS)
                || !allowed(&w["anchor"], &["stage_start", "stage_end"])
                || w["sequence_id"] != s["id"]
                || !ids.is_some_and(|a| a.contains(&w["stage_id"]))
                || w["offset_ticks"]
                    .as_i64()
                    .is_none_or(|n| n.unsigned_abs() > motion::MAX_TICKS)
            {
                add("イベントの参照Motion/Offset不正");
            }
            if e.get("target_role").is_some()
                && !allowed(&e["target_role"], &["attacker", "defender"])
            {
                add("イベント対象役割不正");
            }
            if allowed(&e["type"], &["voice_request", "se_request"])
                && !e["settings"]["voice_identifier"].is_string()
            {
                add("Voice/SE識別子不正");
            }
            if e["type"] == "reaction_motion" && !allowed(&e["settings"]["motion"], MOTIONS) {
                add("被弾Motion不正");
            }
            if export
                && e["type"] != "annotation"
                && (e["approved"] != true
                    || !allowed(&e["evidence_status"], &["observed", "adopted"]))
            {
                add("イベント未承認");
            }
        }
    } else {
        add("イベント配列不正");
    }
    issues
}
pub fn validate_library(p: &Value, export: bool) -> Result<Vec<String>> {
    let mut issues = vec![];
    let bases = obj(&p["base_presets"])?;
    for (key, base) in bases {
        issues.extend(validate_effective(base, &base["markers"], key, export));
    }
    for (cid, by) in obj(&p["character_overrides"])? {
        if !valid_name(cid) {
            issues.push("Character ID不正".into());
            continue;
        }
        for (key, over) in obj(by)? {
            let ctx = format!("{cid}/{key}");
            let Some(base) = bases.get(key) else {
                issues.push(format!("{ctx}: Base Presetなし"));
                continue;
            };
            if let Some(patches) = over["event_overrides"].as_object() {
                for mid in patches.keys() {
                    if !arr(&base["markers"])?
                        .iter()
                        .any(|e| e["id"] == mid.as_str())
                    {
                        issues.push(format!("{ctx}: 継承イベント {mid} がありません"));
                    }
                }
            }
            match motion::effective_preset(p, key, Some(cid)) {
                Ok(e) => issues.extend(validate_effective(
                    &e["sequence"],
                    &e["markers"],
                    &ctx,
                    export
                        && ["motion_override", "event_overrides", "added_events"]
                            .iter()
                            .any(|k| over.get(*k).is_some()),
                )),
                Err(e) => issues.push(format!("{ctx}: {e}")),
            }
        }
    }
    Ok(issues)
}
fn clean_marker(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        o.remove("note");
        if let Some(s) = o.get_mut("settings").and_then(Value::as_object_mut) {
            s.remove("preview_number");
        }
    }
}
fn clean_events(v: &mut Value) -> Result<()> {
    let a = arr_mut(v)?;
    a.retain(|m| m["type"] != "annotation");
    for m in a {
        clean_marker(m);
    }
    Ok(())
}
pub fn export_library(p: &Value) -> Result<Value> {
    let issues = validate_library(p, true)?;
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    let mut out = json!({"schema_version":1,"kind":"battle_motion_timing_preset_export","timebase":{"ticks_per_second":60},"base_presets":p["base_presets"],"character_overrides":p["character_overrides"],"source_evidence":p.get("source_evidence").cloned().unwrap_or(json!({}))});
    if allowed(&p["stage_layout"]["status"], &["observed", "adopted"]) {
        out["stage_layout"] = p["stage_layout"].clone();
    }
    for base in obj_mut(&mut out["base_presets"])?.values_mut() {
        clean_events(&mut base["markers"])?;
    }
    for by in obj_mut(&mut out["character_overrides"])?.values_mut() {
        for over in obj_mut(by)?.values_mut() {
            obj_mut(over)?.entry("added_events").or_insert(json!([]));
            clean_events(&mut over["added_events"])?;
            if let Some(patches) = over["event_overrides"].as_object_mut() {
                for patch in patches.values_mut() {
                    clean_marker(patch);
                }
            }
        }
    }
    Ok(out)
}

fn issue(code: &'static str, path: &str, msg: &str, warning: bool) -> motion::Issue {
    motion::Issue {
        code,
        message_ja: msg.into(),
        source_path: path.into(),
        recoverable: true,
        suggested_action: String::new(),
        level: if warning { "warning" } else { "error" },
    }
}
/// Asset observations are path -> actual SHA-256, null/missing means unavailable.
/// The host (phase 4) supplies this map from safe filesystem checks.
pub fn validate_project(
    p: &Value,
    observed: &BTreeMap<String, String>,
    export: bool,
) -> Vec<motion::Issue> {
    let mut out = vec![];
    if p["schema_version"].as_u64() != Some(1) || p["kind"] != "battle_motion_timing_project" {
        out.push(issue("SCHEMA_VERSION", "", "プロジェクト形式不正", false));
        return out;
    }
    if p["timebase"] != json!({"ticks_per_second":60}) {
        out.push(issue("TIMEBASE", "", "時間軸不正", false));
    }
    for k in ["assets", "stage_layout"] {
        if !p[k].is_object() {
            out.push(issue("DATA_SHAPE", k, "オブジェクト形式不正", false));
        }
    }
    for k in ["actors", "sequences", "markers"] {
        if !p[k].is_array() {
            out.push(issue("DATA_SHAPE", k, "配列形式不正", false));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let mut seen = BTreeSet::new();
    for k in ["actors", "sequences", "markers"] {
        if let Some(a) = p[k].as_array() {
            for x in a {
                if !x["id"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && seen.insert(s))
                {
                    out.push(issue("DUPLICATE_ID", k, "ID欠落または重複", false));
                }
            }
        }
    }
    if let Some(assets) = p["assets"].as_object() {
        for (id, a) in assets {
            if !a.is_object() {
                out.push(issue("ASSET_SHAPE", id, "素材形式不正", false));
                continue;
            }
            if !a["sha256"]
                .as_str()
                .is_some_and(crate::resource::valid_digest)
            {
                out.push(issue("HASH_MISSING", id, "素材SHA-256不正", false));
            }
            let loc = a["local_path"].as_str().unwrap_or("");
            match observed.get(loc) {
                None => out.push(issue("ASSET_MISSING", loc, "素材がありません", false)),
                Some(actual) if a["sha256"] != actual.as_str() => {
                    out.push(issue("ASSET_CHANGED", loc, "素材変更あり", false))
                }
                _ => {}
            }
            if let Some(r) = a["unresolved_references"].as_array() {
                for _ in r {
                    out.push(issue("ASSET_UNRESOLVED", id, "素材参照未解決", false));
                }
            }
            if let Some(deps) = a["dependencies"].as_array() {
                for d in deps {
                    let loc = d["local_path"].as_str().unwrap_or("");
                    if !observed.get(loc).is_some_and(|h| d["sha256"] == h.as_str()) {
                        out.push(issue(
                            "DEPENDENCY_MISSING",
                            loc,
                            "依存素材なしまたは変更あり",
                            false,
                        ));
                    }
                }
            }
        }
    }
    if let Some(actors) = p["actors"].as_array() {
        for a in actors {
            let id = a["id"].as_str().unwrap_or("");
            if a["source_ref"]
                .as_str()
                .is_none_or(|k| p["assets"].get(k).is_none())
            {
                out.push(issue("ACTOR_ASSET", id, "Actor素材参照不正", false));
            }
            if !allowed(&a["team"], &["ally", "enemy"])
                || !a["formation_slot"]
                    .as_u64()
                    .is_some_and(|n| (1..=9).contains(&n))
            {
                out.push(issue("FORMATION", id, "陣営またはFormation番号不正", false));
            }
            if !a["scale"].as_f64().is_some_and(|n| n.is_finite())
                || !a["offset"]
                    .as_array()
                    .is_some_and(|v| v.iter().all(|x| x.as_f64().is_some_and(f64::is_finite)))
            {
                out.push(issue("ACTOR_COORD", id, "Actor座標または倍率不正", false));
            }
            if !a["scale"].as_f64().is_some_and(|n| n > 0.0) {
                out.push(issue("ACTOR_SCALE", id, "表示倍率不正", false));
            }
        }
    }
    if let Some(seqs) = p["sequences"].as_array() {
        for s in seqs {
            let id = s["id"].as_str().unwrap_or("");
            let n = s["stages"].as_array().map_or(0, Vec::len);
            match s["action"].as_str() {
                Some(CUSTOM) if !(1..=motion::MAX_STAGES).contains(&n) => {
                    out.push(issue("STAGE_COUNT", id, "Motion件数不正", false))
                }
                Some(CUSTOM) => {}
                Some(a) if action(a).as_ref() == s["stages"].as_array() => {}
                _ => out.push(issue(
                    "STAGE_ORDER",
                    id,
                    "固定順序またはSequence種類不正",
                    false,
                )),
            }
            if !s["stage_ids"].as_array().is_some_and(|a| {
                a.len() == n
                    && a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty()))
                    && a.iter()
                        .filter_map(Value::as_str)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == n
            }) {
                out.push(issue("STAGE_IDS", id, "Motion識別子不正", false));
            }
            match s["wait_after_ticks"].as_array() {
                Some(a) if a.len() == n => {
                    if a.iter()
                        .any(|v| v.as_u64().is_none_or(|n| n > motion::MAX_TICKS))
                        || a.last().is_some_and(|x| x != &json!(0))
                    {
                        out.push(issue("STAGE_WAIT", id, "待機時間不正", false));
                    }
                }
                _ => out.push(issue("STAGE_WAITS", id, "待機時間件数不正", false)),
            }
            if s.get("movement_after").is_some()
                && !s["movement_after"].as_array().is_some_and(|a| {
                    a.len() == n
                        && a.iter().all(|v| motion::parse_movement(v).is_ok())
                        && a.last().is_none_or(Value::is_null)
                })
            {
                out.push(issue("MOVE_INVALID", id, "移動設定不正", false));
            }
            if s["actor_id"]
                .as_str()
                .is_none_or(|id| find_index(&p["actors"], id).is_err())
            {
                out.push(issue("SEQUENCE_ACTOR", id, "Actor参照不正", false));
            }
        }
    }
    let timeline = motion::resolve_timeline(p);
    for item in &timeline.resolved {
        let m = &item["marker"];
        let id = m["id"].as_str().unwrap_or("");
        let tick = item["tick"].as_u64().unwrap_or(0);
        if !allowed(&m["type"], EVENTS) {
            out.push(issue("EVENT_TYPE", id, "未対応Marker種類", false));
        }
        if !m["actor_id"].is_null()
            && m["actor_id"]
                .as_str()
                .is_none_or(|id| find_index(&p["actors"], id).is_err())
        {
            out.push(issue("MARKER_ACTOR", id, "Marker Actor参照不正", false));
        }
        if !allowed(
            &m["evidence_status"],
            &["unverified", "provisional", "observed", "adopted"],
        ) {
            out.push(issue("EVIDENCE_STATUS", id, "根拠状態不正", false));
        }
        let mut ranges = BTreeMap::<&str, (u64, u64)>::new();
        for i in &timeline.intervals {
            let range = ranges
                .entry(&i.sequence_id)
                .or_insert((i.start_tick, i.end_tick));
            range.0 = range.0.min(i.start_tick);
            range.1 = range.1.max(i.end_tick);
        }
        if !ranges.is_empty()
            && !ranges.values().any(|(lo, hi)| *lo <= tick && tick < *hi)
            && m["out_of_range_approved"] != true
        {
            out.push(issue(
                "MARKER_OUTSIDE",
                id,
                "MarkerはSequence範囲外",
                !export,
            ));
        }
        if export
            && m["type"] != "annotation"
            && (m["approved"] != true || !allowed(&m["evidence_status"], &["observed", "adopted"]))
        {
            out.push(issue("MARKER_UNAPPROVED", id, "Marker未承認", false));
        }
        if m["type"] == "reaction_motion" && !allowed(&m["settings"]["motion"], MOTIONS) {
            out.push(issue("REACTION_MOTION", id, "被弾Motion不正", false));
        }
        if export
            && allowed(&m["type"], &["voice_request", "se_request"])
            && !m["settings"]["voice_identifier"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 128)
        {
            out.push(issue(
                if m["type"] == "voice_request" {
                    "VOICE_IDENTIFIER"
                } else {
                    "SE_IDENTIFIER"
                },
                id,
                "Voice/SE識別子不正",
                false,
            ));
        }
    }
    if export {
        let layout = &p["stage_layout"];
        if !allowed(&layout["status"], &["observed", "adopted"]) {
            out.push(issue("LAYOUT_UNVERIFIED", "", "Stage配置未確認", false));
        }
        let params = &layout["parameters"];
        if ![
            "ally_origin",
            "enemy_origin",
            "basis_x",
            "basis_y",
            "foot_anchor",
            "global_scale",
        ]
        .iter()
        .all(|k| params.get(*k).is_some())
        {
            out.push(issue("LAYOUT_PARAMS", "", "Stage配置パラメータ不足", false));
        } else if !params.as_object().is_some_and(|o| {
            o.values().all(|v| {
                if let Some(a) = v.as_array() {
                    a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite))
                } else {
                    v.as_f64().is_some_and(f64::is_finite)
                }
            })
        }) {
            out.push(issue("LAYOUT_FINITE", "", "Stage配置数値不正", false));
        }
        if let Some(s) = p["sequences"].as_array() {
            if s.is_empty() {
                out.push(issue("SEQUENCE_EMPTY", "", "Sequenceなし", false));
            }
            if s.iter().any(|x| x["approved"] != true) {
                out.push(issue("SEQUENCE_UNAPPROVED", "", "Sequence未承認", false));
            }
            if s.iter().any(|x| {
                timeline
                    .intervals
                    .iter()
                    .filter(|i| x["id"] == i.sequence_id.as_str())
                    .count()
                    != x["stages"].as_array().map_or(0, Vec::len)
            }) {
                out.push(issue("STAGES_INCOMPLETE", "", "Motion参照未解決", false));
            }
        }
    }
    out.extend(timeline.issues);
    out
}
pub fn export_project(p: &Value, observed: &BTreeMap<String, String>) -> Result<Value> {
    let problems = validate_project(p, observed, true);
    if !problems.is_empty() {
        return Err(problems
            .iter()
            .map(|i| format!("[{}] {}", i.code, i.message_ja))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let mut out = Map::new();
    for k in [
        "schema_version",
        "timebase",
        "actors",
        "sequences",
        "markers",
        "stage_layout",
        "source_evidence",
    ] {
        out.insert(k.into(), p.get(k).ok_or("出力フィールド欠落")?.clone());
    }
    out.insert("kind".into(), json!("battle_motion_timing_export"));
    let mut assets = Map::new();
    for (id, a) in obj(&p["assets"])? {
        let mut asset = Map::new();
        for k in ["type", "relative_path", "sha256"] {
            asset.insert(k.into(), a.get(k).ok_or("素材出力フィールド欠落")?.clone());
        }
        let deps:Vec<_>=a.get("dependencies").and_then(Value::as_array).into_iter().flatten().map(|d|json!({"type":d["type"],"relative_path":d["relative_path"],"sha256":d["sha256"]})).collect();
        asset.insert("dependencies".into(), json!(deps));
        assets.insert(id.clone(), Value::Object(asset));
    }
    out.insert("assets".into(), Value::Object(assets));
    let mut out = Value::Object(out);
    for a in arr_mut(&mut out["actors"])? {
        let a = obj_mut(a)?;
        a.remove("label");
        a.remove("role");
    }
    clean_events(&mut out["markers"])?;
    let timeline = motion::resolve_timeline(p);
    for m in arr_mut(&mut out["markers"])? {
        m["resolved_tick"] = timeline
            .resolved
            .iter()
            .find(|v| v["id"] == m["id"])
            .ok_or("Marker時刻なし")?["tick"]
            .clone();
    }
    out["resolved_stages"] = json!(timeline.intervals);
    Ok(out)
}
