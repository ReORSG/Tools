use scene_logic::fingerprint::Digest;
use scene_logic::index::SceneId;
use scene_logic::transition::SceneName;
use std::collections::{BTreeMap, BTreeSet};

pub fn validate_ids(input: &str) -> Result<String, String> {
    let entries: Vec<(String, Digest)> = scene_logic::json::parse(input)?;
    let mut names_by_id = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut ids = Vec::with_capacity(entries.len());
    for (name, digest) in &entries {
        if SceneName::new(name).is_none() {
            return Err(format!("{name}: invalid Scene name"));
        }
        if !names.insert(name) {
            return Err(format!("{name}: duplicate Scene name"));
        }
        let id = SceneId::from_digest(*digest).ok_or_else(|| format!("{name}: SceneID is zero"))?;
        if let Some(other) = names_by_id.insert(id, name) {
            return Err(format!(
                "{other}, {name}: SceneID collision ({})",
                id.value()
            ));
        }
        ids.push(id.value());
    }
    serde_json::to_string(&ids).map_err(|error| error.to_string())
}
