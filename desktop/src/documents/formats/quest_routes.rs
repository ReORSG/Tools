use super::story_catalog;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tools_core::{quest, quest_routes};
use tools_platform::read;
pub(crate) const ROUTE_SCENE_ID: &str = "quest/quest_select";
pub const ROUTES: &str = "out/data/quest/quest_routes.json";
pub const ROUTE_SCENE: &str = "out/scene/quest/quest_select.json";

fn with_route_controls<T>(
    raw: &[u8],
    inspect: impl FnOnce(&scene_logic::bindings::Controls<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let mut scene = tools_core::json::parse(raw, read::MAX_READ)?;
    if scene["version"] != 2 || scene["scene"] != ROUTE_SCENE_ID {
        return Err("quest_selectのScene v2原本が必要です。".into());
    }
    let ui = scene["assets"]["ui"]
        .as_object_mut()
        .ok_or("Invalid Scene controls")?;
    let buttons: BTreeMap<String, Value> =
        serde_json::from_value(ui.remove("button").ok_or("Invalid Scene buttons")?)
            .map_err(|e| e.to_string())?;
    let toggles = ui
        .remove("toggle button")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let controls = scene_logic::document::wire_control_index(&buttons, &toggles)
        .map_err(|e| format!("{e:?}"))?;
    inspect(&controls)
}

pub fn route_candidates(root: &Path) -> Result<Vec<String>, String> {
    let file = crate::scene_catalog::resolve(root, ROUTE_SCENE_ID)?;
    let raw = read::read_at(root, &file, read::MAX_READ).map_err(|e| e.to_string())?;
    with_route_controls(&raw, |controls| {
        Ok(controls
            .button_names()
            .unique
            .into_iter()
            .map(str::to_owned)
            .collect())
    })
}

pub(crate) fn validate_route_scene(
    raw: &[u8],
    routes: &Value,
    stories: &BTreeSet<u32>,
) -> Result<(), String> {
    with_route_controls(raw, |controls| {
        let names = controls.button_names();
        let fixed: BTreeSet<_> = names.unique.into_iter().chain(names.ambiguous).collect();
        for key in routes.as_object().ok_or("Invalid route table")?.keys() {
            if let Some(sid) = quest_routes::story_sid(key)? {
                if fixed.contains(key.as_str()) {
                    return Err(format!(
                        "{key}: 固定ボタンとストーリーキーが衝突しています。"
                    ));
                }
                if !stories.contains(&sid) {
                    return Err(format!("{key}: 実在する話がありません。"));
                }
                continue;
            }
            if controls.external_button(key).is_err() {
                return Err(format!("{key}: 実Sceneに一意な同名ボタンがありません。"));
            }
        }
        Ok(())
    })
}

pub(crate) fn story_references(
    root: &Path,
    routes: &Value,
    published_quests: Option<&BTreeSet<u32>>,
) -> Result<BTreeSet<u32>, String> {
    let entries = routes.as_object().ok_or("Invalid route table")?;
    let has_story_routes = entries.keys().any(|key| key.starts_with("story/"));
    let has_story_quests = published_quests.is_some_and(|ids| {
        ids.iter()
            .any(|id| quest_routes::story_coordinate(*id).is_some())
    });
    let stories = match story_catalog::story_ids(root) {
        Ok(ids) => ids,
        Err(error) if has_story_routes || has_story_quests => return Err(error),
        Err(_) => return Ok(BTreeSet::new()),
    };
    if let Some(published) = published_quests {
        for sid in published
            .iter()
            .filter(|id| quest_routes::story_coordinate(**id).is_some())
        {
            if !stories.contains(sid) {
                return Err(format!(
                    "story/{sid}: 公開対象Questに対応する話が存在しません。"
                ));
            }
            if entries.get(&format!("story/{sid}")).and_then(Value::as_u64) != Some(u64::from(*sid))
            {
                return Err(format!("story/{sid}: 公開対象の話が未割当です。"));
            }
        }
    }
    Ok(stories)
}

pub fn route_encode(
    root: &Path,
    text: &str,
    reference: Option<&(String, String)>,
) -> Result<String, String> {
    let routes = quest_routes::parse(text.as_bytes())?;
    let entries = routes.as_object().ok_or("Invalid route table")?;
    if !entries.is_empty() {
        let (expected_file, hash) = reference.ok_or("Reload Quest Select Scene")?;
        let file = crate::scene_catalog::resolve(root, ROUTE_SCENE_ID)?;
        if &file != expected_file {
            return Err("Quest Select Scene moved; reopen the document".into());
        }
        let raw = read::read_at(root, &file, read::MAX_READ).map_err(|e| e.to_string())?;
        if read::digest(&raw) != *hash {
            return Err("Quest Select Scene changed; reopen the document".into());
        }
        let stories = story_references(root, &routes, None)?;
        validate_route_scene(&raw, &routes, &stories)?;
        for id in entries.values() {
            let file = format!("out/quest/{}.json", id.as_u64().ok_or("Invalid Quest ID")?);
            let bytes =
                read::read_at(root, &file, quest::MAX_BYTES).map_err(|e| format!("{file}: {e}"))?;
            quest::serialize(&quest::parse(&bytes)?)?;
        }
    }
    let rows = json!(
        entries
            .iter()
            .map(|(key, value)| json!([key, value]))
            .collect::<Vec<_>>()
    );
    quest_routes::encode(&rows)
}
