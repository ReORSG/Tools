use super::add;
use crate::{quest, Result};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

const ROUTES: &str = "out/data/quest/quest_routes.json";

pub(super) fn collect_quests<'a>(
    input: &'a BTreeMap<String, Vec<u8>>,
    read: &mut impl FnMut(&str, usize) -> Result<&'a Vec<u8>>,
    out: &mut BTreeMap<String, Vec<u8>>,
    kinds: &mut BTreeMap<String, String>,
    skills: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
    routes_validated: bool,
) -> Result<()> {
    let paths: Vec<_> = input
        .keys()
        .filter(|p| {
            p.strip_prefix("out/quest/")
                .is_some_and(|n| !n.contains('/') && n.ends_with(".json"))
        })
        .collect();
    if paths.is_empty() {
        return Err("Quest JSONなし".into());
    }
    for path in paths {
        let id =
            crate::quest_index::parse_file_name(&path[10..]).ok_or("Invalid Quest filename")?;
        let raw = read(path, quest::MAX_BYTES)?;
        let serialized = publish_quest(raw, id, skills, items)?;
        add(
            out,
            kinds,
            &path[4..],
            serialized
                .map(String::into_bytes)
                .unwrap_or_else(|| raw.clone()),
            Some("quest_json"),
        )?;
    }
    // Route bytes are permitted only after the SceneLogic adapter supplies a validated result.
    if input.contains_key(ROUTES) {
        let raw = read(ROUTES, quest::MAX_BYTES)?;
        let routes = crate::quest_routes::parse(raw)?;
        let quest_ids = kinds
            .iter()
            .filter(|(_, k)| k.as_str() == "quest_json")
            .filter_map(|(p, _)| {
                p.rsplit('/')
                    .next()
                    .and_then(crate::quest_index::parse_file_name)
            })
            .collect();
        crate::quest_routes::check_quest_ids(&routes, &quest_ids)?;
        if routes.as_object().is_some_and(|m| !m.is_empty()) {
            if !routes_validated {
                return Err("SceneLogicでQuest遷移の検証が必要".into());
            }
            let mut candidates = input.keys().filter(|path| {
                path.starts_with("out/scene/")
                    && path.rsplit('/').next() == Some("quest_select.json")
            });
            let path = candidates.next().ok_or("Quest Select Scene missing")?;
            if candidates.next().is_some() {
                return Err("Duplicate Quest Select Scene".into());
            }
            read(path, 32 * 1024 * 1024)?;
        }
        add(
            out,
            kinds,
            &ROUTES[4..],
            raw.clone(),
            Some("quest_routes_json"),
        )?;
    }
    Ok(())
}

pub fn publish_quest(
    raw: &[u8],
    quest_id: u32,
    skills: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
) -> Result<Option<String>> {
    let mut doc = quest::parse(raw).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    let mut changed = false;
    if let Some(statuses) = doc["enemy_status"].as_object_mut() {
        for (id, status) in statuses {
            if !status.is_object() {
                continue;
            }
            let mut resolved = [0; 2];
            for (index, field) in ["skill1", "skill2"].into_iter().enumerate() {
                let label = format!("Quest {quest_id}/EnemyID {id}/{field}: {}", status[field]);
                let value = quest::public_skill_id(&status[field])
                    .map_err(|error| format!("{label}: {error}"))?;
                if value != 0 && !skills.contains(&value) {
                    return Err(format!("{label}: Skill Master ID missing"));
                }
                resolved[index] = value;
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
