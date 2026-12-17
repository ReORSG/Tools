use serde_json::json;
use std::path::Path;
use tools_core::{quest, quest_routes};
use tools_platform::read;
pub const ROUTES: &str = "out/data/quest/quest_routes.json";
pub const ROUTE_SCENE: &str = "out/scene/quest_select.json";

pub fn route_encode(
    root: &Path,
    text: &str,
    reference: Option<&(String, String)>,
) -> Result<String, String> {
    let routes = quest_routes::parse(text.as_bytes())?;
    let entries = routes.as_object().ok_or("Invalid route table")?;
    if !entries.is_empty() {
        let (_, hash) = reference.ok_or("Reload Quest Select Scene")?;
        let raw = read::read_at(root, ROUTE_SCENE, read::MAX_READ).map_err(|e| e.to_string())?;
        if read::digest(&raw) != *hash {
            return Err("Quest Select Scene changed; reopen the document".into());
        }
        let scene_text = std::str::from_utf8(&raw).map_err(|e| e.to_string())?;
        let scene = scene_logic::document::SceneDocument::parse(
            scene_text.trim_start_matches('\u{feff}'),
            scene_logic::transition::SceneName::new("quest_select").unwrap(),
        )?;
        let layout = scene.layout().map_err(|e| format!("{e:?}"))?;
        let controls = scene_logic::bindings::Controls::for_layout(&layout, |_, _| false);
        let names = controls.button_names();
        for (key, id) in entries {
            if !names.unique.contains(&key.as_str()) {
                return Err(format!("Unknown or ambiguous Scene button: {key}"));
            }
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
