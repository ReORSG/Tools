use scene_logic::document::TransitionBinding;
use serde_json::Value;

pub fn validate(input: &str) -> Result<String, String> {
    let values: Vec<Value> = scene_logic::json::parse(input)?;
    let issues: Vec<_> = values
        .iter()
        .map(|value| {
            TransitionBinding::parse(value)
                .err()
                .map(|issue| format!("{issue:?}"))
        })
        .collect();
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}
