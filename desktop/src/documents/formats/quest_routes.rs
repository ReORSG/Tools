use serde_json::{Value, json};
use std::collections::BTreeMap;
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

pub(crate) fn validate_route_scene(raw: &[u8], routes: &Value) -> Result<(), String> {
    with_route_controls(raw, |controls| {
        for key in routes.as_object().ok_or("Invalid route table")?.keys() {
            if controls.external_button(key).is_err() {
                return Err(format!("{key}: 実Sceneに一意な同名ボタンがありません。"));
            }
        }
        Ok(())
    })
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
        validate_route_scene(&raw, &routes)?;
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
