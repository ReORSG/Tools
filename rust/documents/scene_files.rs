//! File picker rules belong to the WebView editor. Runtime routes can be nested.
use scene_logic::transition::SceneName;
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) fn valid_filename(name: &str) -> bool {
    SceneName::new(name).is_some() && !reserved(name)
}

// SceneName has already ruled out uppercase, dots and invalid characters.
fn reserved(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || matches!(
            name.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
}

/// Called after the structural check so that condition errors take precedence.
pub(crate) fn reserved_destination(transition: &Value) -> Option<i32> {
    if transition["mode"] == "normal" {
        return reserved(transition["scene"].as_str()?).then_some(0);
    }
    let index = transition["routes"]
        .as_array()?
        .iter()
        .position(|route| route["scene"].as_str().is_some_and(reserved))?;
    i32::try_from(index + 1).ok()
}

#[derive(Default)]
pub(crate) struct SceneCandidates(BTreeSet<String>);

impl SceneCandidates {
    pub(crate) fn add(&mut self, path: &str) {
        let Some(name) = path
            .strip_prefix("out/scene/")
            .and_then(|p| p.strip_suffix(".json"))
        else {
            return;
        };
        if !name.contains('/') && valid_filename(name) {
            self.0.insert(name.to_owned());
        }
    }

    pub(crate) fn finish(self) -> Vec<String> {
        self.0.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picker_excludes_reserved_and_nested_paths_but_manual_routes_allow_folders() {
        let mut items = SceneCandidates::default();
        for name in [
            "z",
            "a",
            "a",
            "con",
            "com1",
            "lpt9",
            "lpt10",
            "scene_index",
            "a/b",
            "A",
        ] {
            items.add(&format!("out/scene/{name}.json"));
        }
        items.add("out/scene/a.json.bak");
        items.add("other/c.json");
        assert_eq!(items.finish(), ["a", "lpt10", "z"]);
        assert!(valid_filename("a/b"));
        assert!(valid_filename(&"a".repeat(120)));
        assert!(!valid_filename(&"a".repeat(121)));
        assert_eq!(
            reserved_destination(&json!({"mode":"normal","scene":"nul"})),
            Some(0)
        );
        assert_eq!(
            reserved_destination(
                &json!({"mode":"conditional","routes":[{"scene":"a/b"},{"scene":"com9"}]})
            ),
            Some(2)
        );
    }
}
