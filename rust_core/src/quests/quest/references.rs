use super::contract::{id, public_skill_id};
use super::waves::{enemies, sorted_waves};
use crate::canonical;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Serialize)]
pub struct ReferenceFinding {
    pub severity: &'static str,
    pub code: &'static str,
    pub path: String,
    pub message: String,
}

/// Pure reference checks. None means catalog unavailable, not an empty catalog.
pub fn references(
    doc: &Value,
    enemy_ids: Option<&BTreeSet<u32>>,
    skills: Option<&BTreeSet<u32>>,
    items: Option<&BTreeSet<u32>>,
) -> Vec<ReferenceFinding> {
    let mut out = vec![];
    let mut add = |severity, code, path: String, message: String| {
        out.push(ReferenceFinding {
            severity,
            code,
            path,
            message,
        })
    };
    if enemy_ids.is_none() {
        add(
            "unverified",
            "ENEMY_DIRECTORY_MISSING",
            "/".into(),
            "敵素材未確認".into(),
        );
    }
    if skills.is_none() {
        add(
            "unverified",
            "SKILLS_UNVERIFIED",
            "/".into(),
            "Skill Master未確認".into(),
        );
    }
    if items.is_none() {
        add(
            "unverified",
            "ITEMS_UNVERIFIED",
            "/".into(),
            "Offline Item CSV未確認".into(),
        );
    }
    if let Some(status) = doc["enemy_status"].as_object() {
        for (k, e) in status {
            if !e.is_object() {
                continue;
            }
            let mut resolved = vec![];
            for f in ["skill1", "skill2"] {
                let path = format!("/enemy_status/{k}/{f}");
                match public_skill_id(&e[f]) {
                    Ok(n) => {
                        resolved.push(n);
                        if n != 0 && skills.is_some_and(|s| !s.contains(&n)) {
                            add(
                                "reference_error",
                                "SKILL_NOT_FOUND",
                                path,
                                format!("Skill ID {n} がありません"),
                            );
                        }
                    }
                    Err(e) => add("reference_error", "SKILL_NOT_FOUND", path, e),
                }
            }
            if resolved.len() == 2 && resolved[0] != 0 && resolved[0] == resolved[1] {
                add(
                    "reference_error",
                    "SKILL_DUPLICATE",
                    format!("/enemy_status/{k}/skill2"),
                    "同一非ゼロSkill ID".into(),
                );
            }
        }
    }
    if let Some(items) = items {
        if let Some(rewards) = doc["clear_rewards"].as_array() {
            for (i, r) in rewards.iter().enumerate() {
                if id(&r["item_id"]).is_some_and(|n| !items.contains(&n)) {
                    add(
                        "reference_error",
                        "REWARD_ITEM_NOT_FOUND",
                        format!("/clear_rewards/{i}/item_id"),
                        "初回報酬ItemIDがありません".into(),
                    );
                }
            }
        }
    }
    for w in sorted_waves(doc) {
        let wave = &doc[&w];
        let group = if wave["placement"]["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (place, e) in enemies(wave) {
            let path = format!("/{w}/placement/{group}/{place}");
            if id(&e["id"]).is_some_and(|n| enemy_ids.is_some_and(|s| !s.contains(&n))) {
                add(
                    "warning",
                    "ENEMY_ASSET_NOT_FOUND",
                    format!("{path}/id"),
                    "Enemyの既定プレビュー素材がありません".into(),
                );
            }
            if let (Some(items), Some(drops)) = (items, e["drop"].as_object()) {
                for key in drops.keys() {
                    if canonical(key, 1, u32::MAX as u64)
                        .ok()
                        .is_none_or(|n| !items.contains(&(n as u32)))
                    {
                        add(
                            "reference_error",
                            "ITEM_NOT_FOUND",
                            format!("{path}/drop/{key}"),
                            "ItemIDがありません".into(),
                        );
                    }
                }
            }
        }
    }
    out
}
