use scene_logic::fingerprint::Digest;
use scene_logic::index::{IndexError, SceneId, SceneIndex};
use scene_logic::transition::SceneName;

pub fn resolve_overlays(input: &str) -> Result<String, String> {
    let value: serde_json::Value = scene_logic::json::parse(input)?;
    let root = scene_logic::document::SceneDocument::from_value(value["root"].clone(), None)?;
    super::scene_formal::validate(&root)?;
    let scenes = value["scenes"]
        .as_object()
        .ok_or("Missing overlay Scene documents")?;
    let ordered = scene_logic::document::resolve_overlays(&root, |name| {
        let raw = scenes
            .get(name.as_str())
            .and_then(serde_json::Value::as_str)
            .ok_or("Missing overlay Scene reference")?;
        scene_logic::document::SceneDocument::parse(raw, name)
    })
    .map_err(|error| error.to_string())?;
    for scene in &ordered {
        super::scene_formal::validate(scene)
            .map_err(|error| format!("{}: {error}", scene.scene))?;
    }
    serde_json::to_string(&ordered.iter().map(|scene| &scene.scene).collect::<Vec<_>>())
        .map_err(|error| error.to_string())
}

pub fn validate_ids(input: &str) -> Result<String, String> {
    let entries: Vec<(String, Digest)> = scene_logic::json::parse(input)?;
    let entries = entries
        .iter()
        .map(|(name, digest)| {
            let name = SceneName::new(name).ok_or_else(|| format!("{name}: invalid Scene name"))?;
            Ok((name, *digest))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let index = SceneIndex::from_digests(entries.iter().copied())
        .map_err(|error| index_diagnostic(error, &entries))?;
    let ids = entries
        .iter()
        .map(|(name, _)| index.id(*name).map(SceneId::value))
        .collect::<Option<Vec<_>>>()
        .ok_or("Validated Scene missing from index")?;
    serde_json::to_string(&ids).map_err(|error| error.to_string())
}

fn index_diagnostic(error: IndexError<'_>, entries: &[(SceneName<'_>, Digest)]) -> String {
    match error {
        IndexError::InvalidId(name) => format!("{}: SceneID is zero", name.as_str()),
        IndexError::IdMismatch(name) => format!("{}: SceneID mismatch", name.as_str()),
        IndexError::DuplicateName(name) => format!("{}: duplicate Scene name", name.as_str()),
        IndexError::Collision { first, second } => {
            let message = format!("{}, {}: SceneID collision", first.as_str(), second.as_str());
            if let Some(id) = entries
                .iter()
                .find(|(name, _)| *name == first)
                .and_then(|(_, digest)| SceneId::from_digest(*digest))
            {
                return format!("{message} ({})", id.value());
            }
            message
        }
    }
}
