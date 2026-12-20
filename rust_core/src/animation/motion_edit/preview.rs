use super::schema::obj;
use super::sequence::{check_stage_arrays, finish, repair};
use super::validation::validate_library;
use crate::{motion, Result};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub fn preview_repair(sequence: &Value, markers: &Value) -> Result<Value> {
    let mut sequence = sequence.clone();
    check_stage_arrays(&mut sequence)?;
    finish_preview(sequence, markers.clone())
}

pub(super) fn finish_preview(mut sequence: Value, markers: Value) -> Result<Value> {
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
