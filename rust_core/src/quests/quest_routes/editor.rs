use crate::Result;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn editor_route_row(
    key: &str,
    id_text: &str,
    button_exists: bool,
    existing: &[(String, u32)],
    edited_index: Option<usize>,
    quest_ids: &BTreeSet<u32>,
) -> Result<u32> {
    if !button_exists {
        return Err("保存済みSceneの一意なボタン名を完全一致で指定してください。".into());
    }
    let id = crate::canonical(id_text, 0, u32::MAX as u64)
        .ok()
        .map(|id| id as u32)
        .filter(|id| quest_ids.contains(id))
        .ok_or("実在するQuestの正規10進IDを指定してください。")?;
    super::hall_label(id)?;
    if existing
        .iter()
        .enumerate()
        .any(|(index, (existing, _))| Some(index) != edited_index && existing == key)
    {
        return Err("ボタンキーが登録済みです。既存対応を編集してください。".into());
    }
    Ok(id)
}

pub(crate) fn editor_import_additions(
    existing: Vec<(String, u32)>,
    imported: Vec<(String, u32)>,
    buttons: &BTreeSet<String>,
    quest_ids: &BTreeSet<u32>,
) -> Result<Vec<(String, u32)>> {
    let existing: BTreeMap<_, _> = existing.into_iter().collect();
    let mut additions = Vec::new();
    for (key, id) in imported {
        super::hall_label(id)?;
        if let Some(previous) = existing.get(&key) {
            if *previous != id {
                return Err(format!("既存の対応と競合しています: {key}"));
            }
        } else {
            if !buttons.contains(&key) || !quest_ids.contains(&id) {
                return Err(format!("参照候補がありません: {key} → {id}"));
            }
            additions.push((key, id));
        }
    }
    Ok(additions)
}

pub(crate) fn editor_route_status(
    rows: &[(String, u32)],
    buttons: &BTreeSet<String>,
    quest_ids: &BTreeSet<u32>,
) -> Value {
    let used: BTreeSet<_> = rows.iter().map(|(key, _)| key.as_str()).collect();
    let unmapped = buttons
        .iter()
        .filter(|key| !used.contains(key.as_str()))
        .count();
    let issues: Vec<_> = rows
        .iter()
        .map(|(key, id)| {
            if !buttons.contains(key) {
                "missing_button"
            } else if !quest_ids.contains(id) {
                "missing_quest"
            } else {
                "resolved"
            }
        })
        .collect();
    json!({"unmapped": unmapped, "issues": issues})
}
