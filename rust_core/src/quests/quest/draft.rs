use super::contract::{parse, positive_count};
use super::validation::validate;
use super::waves::{enemies, sorted_waves};
use crate::{Result, MAX_SAFE_COUNT};
use serde_json::{json, Value};

pub fn integer_fields(doc: &Value) -> Vec<String> {
    let mut out = vec![];
    if let Some(a) = doc["clear_rewards"].as_array() {
        for (i, r) in a.iter().enumerate() {
            if r.get("item_id").is_some() {
                out.push(format!("/clear_rewards/{i}/item_id"));
            }
        }
    }
    if let Some(s) = doc["enemy_status"].as_object() {
        for (id, r) in s {
            for key in [
                "attribute",
                "speed",
                "gold",
                "skill1",
                "skill2",
                "objecttype",
                "animationeffect",
            ] {
                if r.get(key).is_some() {
                    out.push(format!("/enemy_status/{}/{key}", pointer_segment(id)));
                }
            }
        }
    }
    for w in sorted_waves(doc) {
        let p = &doc[&w]["placement"];
        for k in ["min_count", "max_count"] {
            if p.get(k).is_some() {
                out.push(format!("/{w}/placement/{k}"));
            }
        }
        let group = if p["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (k, e) in enemies(&doc[&w]) {
            let base = format!("/{w}/placement/{group}/{}", pointer_segment(&k));
            for f in ["id", "bosstype"] {
                if e.get(f).is_some() {
                    out.push(format!("{base}/{f}"));
                }
            }
            if let Some(m) = e["multi"].as_array() {
                for i in 0..m.len() {
                    out.push(format!("{base}/multi/{i}"));
                }
            }
        }
    }
    out
}

pub fn invalid_reward_counts(doc: &Value) -> Vec<String> {
    let mut out = vec![];
    if let Some(a) = doc["clear_rewards"].as_array() {
        for (i, r) in a.iter().enumerate() {
            if r.get("count").is_some_and(|v| positive_count(v).is_none()) {
                out.push(format!("/clear_rewards/{i}/count"));
            }
        }
    }
    for w in sorted_waves(doc) {
        let group = if doc[&w]["placement"]["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (k, e) in enemies(&doc[&w]) {
            if let Some(o) = e["drop"].as_object() {
                for (id, r) in o {
                    if r.get("count").is_some_and(|v| positive_count(v).is_none()) {
                        out.push(format!(
                            "/{w}/placement/{group}/{}/drop/{}/count",
                            pointer_segment(&k),
                            pointer_segment(id)
                        ));
                    }
                }
            }
        }
    }
    out
}

fn pointer_segment(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn decimal_token(value: &Value) -> bool {
    value
        .as_number()
        .is_some_and(|number| number.to_string().contains(['.', 'e', 'E']))
}

/// Preserve invalid integer tokens as editable strings before a JavaScript number conversion.
pub fn editor_open(raw: &[u8]) -> Result<Value> {
    let mut document = parse(raw)?;
    if !document.is_object() {
        return Err("Quest root must be an object".into());
    }
    let findings = validate(&document);
    for path in invalid_reward_counts(&document) {
        if let Some(value) = document.pointer_mut(&path).filter(|v| v.is_number()) {
            *value = json!(value.to_string());
        }
    }
    for path in integer_fields(&document) {
        if let Some(value) = document.pointer_mut(&path).filter(|v| decimal_token(v)) {
            *value = json!(value.to_string());
        }
    }
    Ok(json!({"document":document,"findings":findings}))
}

pub fn editor_json_check(raw: &[u8]) -> Result<Value> {
    let doc = parse(raw)?;
    if !doc.is_object() {
        return Err("Quest root must be an object".into());
    }
    if let Some(path) = invalid_reward_counts(&doc).first() {
        return Err(format!(
            "{path}: count must be an exact JSON integer between 1 and {MAX_SAFE_COUNT}"
        ));
    }
    for path in integer_fields(&doc) {
        if doc
            .pointer(&path)
            .is_some_and(|v| v.is_null() || decimal_token(v))
        {
            return Err(format!(
                "{path}: an exact integer or valid Skill reference is required"
            ));
        }
    }
    Ok(json!({"valid":true}))
}
