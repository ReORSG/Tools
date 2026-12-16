use scene_logic::fingerprint::Digest;
use scene_logic::index::{IndexError, SceneId, SceneIndex};
use scene_logic::transition::SceneName;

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
