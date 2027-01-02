use super::{Outputs, Sources};
use crate::{Result, quest};
use serde_json::json;
use std::collections::BTreeSet;

const ROUTES: &str = "out/data/quest/quest_routes.json";

pub(super) fn collect_quests(
    sources: &mut Sources<'_>,
    outputs: &mut Outputs,
    skills: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
    routes_validated: bool,
) -> Result<()> {
    let paths: Vec<_> = sources
        .paths()
        .filter(|p| {
            p.strip_prefix("out/quest/")
                .is_some_and(|n| !n.contains('/') && n.ends_with(".json"))
        })
        .collect();
    if paths.is_empty() {
        return Err("Quest JSONなし".into());
    }
    let mut quest_ids = BTreeSet::new();
    for path in paths {
        let id =
            crate::quest_index::parse_file_name(&path[10..]).ok_or("Invalid Quest filename")?;
        let raw = sources.read(path, quest::MAX_BYTES)?;
        let serialized = publish_quest(raw, id, skills, items)?;
        outputs.add(
            &path[4..],
            serialized
                .map(String::into_bytes)
                .unwrap_or_else(|| raw.clone()),
            Some("quest_json"),
        )?;
        quest_ids.insert(id);
    }
    // Route bytes are permitted only after the SceneLogic adapter supplies a validated result.
    if sources.contains(ROUTES) {
        let raw = sources.read(ROUTES, quest::MAX_BYTES)?;
        let routes = crate::quest_routes::parse(raw)?;
        crate::quest_routes::check_quest_ids(&routes, &quest_ids)?;
        if routes.as_object().is_some_and(|m| !m.is_empty()) {
            if !routes_validated {
                return Err("SceneLogicでQuest遷移の検証が必要".into());
            }
            let mut candidates = sources.paths().filter(|path| {
                path.starts_with("out/scene/")
                    && path.rsplit('/').next() == Some("quest_select.json")
            });
            let path = candidates.next().ok_or("Quest Select Scene missing")?;
            if candidates.next().is_some() {
                return Err("Duplicate Quest Select Scene".into());
            }
            sources.read(path, 32 * 1024 * 1024)?;
        }
        outputs.add(&ROUTES[4..], raw.clone(), Some("quest_routes_json"))?;
    }
    Ok(())
}

pub fn publish_quest(
    raw: &[u8],
    quest_id: u32,
    skills: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
) -> Result<Option<String>> {
    crate::quest_routes::hall_label(quest_id)?;
    let mut doc = quest::parse(raw).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    let mut changed = false;
    if let Some(statuses) = doc["enemy_status"].as_object_mut() {
        for (id, status) in statuses {
            if !status.is_object() {
                continue;
            }
            let mut resolved = [0; 2];
            for (resolved_id, field) in resolved.iter_mut().zip(["skill1", "skill2"]) {
                let raw = &status[field];
                let label = || format!("Quest {quest_id}/EnemyID {id}/{field}: {raw}");
                *resolved_id =
                    quest::public_skill_id(raw).map_err(|error| format!("{}: {error}", label()))?;
                if *resolved_id != 0 && !skills.contains(resolved_id) {
                    return Err(format!("{}: Skill Master ID missing", label()));
                }
            }
            if resolved[0] != 0 && resolved[0] == resolved[1] {
                return Err(format!(
                    "Quest {quest_id}/EnemyID {id}/skill2: \u{91cd}\u{8907} Skill ID {}",
                    resolved[1]
                ));
            }
            for (field, value) in ["skill1", "skill2"].into_iter().zip(resolved) {
                changed |= status[field].is_string();
                status[field] = json!(value);
            }
        }
    }
    for field in ["difficulty", "clear_exp"] {
        if !doc[field].is_number() {
            return Err(format!(
                "QUEST_STRUCTURE: Quest {quest_id}/{field}: JSON数値が必要です。"
            ));
        }
    }
    let expected_difficulty =
        quest::difficulty(&doc).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    changed |= doc["difficulty"].as_u64() != Some(expected_difficulty);
    let serialized = quest::serialize(&doc).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    let findings = quest::references(&doc, None, Some(skills), Some(items));
    if let Some(finding) = findings.iter().find(|f| f.severity == "reference_error") {
        return Err(format!(
            "Quest {quest_id}{}: Offline Item ID: {}",
            finding.path, finding.message
        ));
    }
    Ok(changed.then_some(serialized))
}
