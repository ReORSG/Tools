use super::identity::Ids;
use super::presets::preset_edit;
use super::schema::{arr, arr_mut, obj, obj_mut, string, FIELDS};
use super::validation::validate_library;
use crate::{motion, Result};
use serde_json::{json, Value};

pub(super) fn edit_library(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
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
