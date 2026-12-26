use crate::Result;
use serde_json::{json, Map, Value};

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

pub(super) const FIELDS: &[&str] = &[
    "action",
    "start_tick",
    "stages",
    "stage_ids",
    "wait_after_ticks",
    "movement_after",
    "loop_ends",
    "approved",
];

pub(super) const STAGE_FIELDS: &[&str] =
    &["stages", "stage_ids", "wait_after_ticks", "movement_after"];

pub(super) const CUSTOM: &str = "custom_sequence";

pub(super) fn obj(v: &Value) -> Result<&Map<String, Value>> {
    v.as_object().ok_or("オブジェクトが必要".into())
}

pub(super) fn obj_mut(v: &mut Value) -> Result<&mut Map<String, Value>> {
    v.as_object_mut().ok_or("オブジェクトが必要".into())
}

pub(super) fn arr(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or("配列が必要".into())
}

pub(super) fn arr_mut(v: &mut Value) -> Result<&mut Vec<Value>> {
    v.as_array_mut().ok_or("配列が必要".into())
}

pub(super) fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or("文字列が必要".into())
}

pub(super) fn allowed(v: &Value, choices: &[&str]) -> bool {
    v.as_str().is_some_and(|s| choices.contains(&s))
}

pub(super) fn action(a: &str) -> Option<Vec<Value>> {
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

pub(super) fn valid_name(s: &str) -> bool {
    s.len() <= 96
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
}

pub(super) fn find_index(v: &Value, id: &str) -> Result<usize> {
    arr(v)?
        .iter()
        .position(|x| x["id"] == id)
        .ok_or("識別子が見つかりません".into())
}

pub(super) fn actor_motion<'a>(p: &'a Value, id: &str) -> Result<&'a Map<String, Value>> {
    let actor = &p["actors"][find_index(&p["actors"], id)?];
    obj(&p["assets"][string(&actor["source_ref"])?]["armatures"][string(&actor["armature_name"])?])
}
