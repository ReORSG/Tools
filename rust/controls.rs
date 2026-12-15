use scene_logic::bindings::{BindingError, Control, Controls, InteractiveKind};
use std::collections::BTreeSet;

pub fn classify_buttons(input: &str) -> Result<String, String> {
    let identifiers: Vec<String> =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let controls = Controls::new(identifiers.iter().map(|name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }));
    let mut unique = Vec::new();
    let mut ambiguous = Vec::new();
    for name in identifiers
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
    {
        // Query the same lookup that checks authored external bindings.
        let classification = match controls.external_mapping([(name, ())], |_| true) {
            Ok(_) => &mut unique,
            Err(BindingError::AmbiguousControl(_)) => &mut ambiguous,
            Err(error) => return Err(format!("{error:?}")),
        };
        classification.push(name);
    }
    serde_json::to_string(&[unique, ambiguous]).map_err(|error| error.to_string())
}

pub fn validate_routes(input: &str) -> Result<String, String> {
    type RouteRequest = (Vec<(String, u32)>, Vec<String>, BTreeSet<u32>);
    let (rows, buttons, known): RouteRequest =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let controls = Controls::new(buttons.iter().map(|name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }));
    let mut issues = Vec::new();
    for (index, (name, &target)) in rows.iter().map(|(name, target)| (name, target)).enumerate() {
        let exists = known.contains(&target);
        match controls.external_mapping([(name.as_str(), target)], |target| known.contains(target))
        {
            Ok(_) => {}
            Err(BindingError::MissingControl(_) | BindingError::AmbiguousControl(_)) => {
                issues.push((index, "button"));
                if !exists {
                    issues.push((index, "quest"));
                }
            }
            Err(BindingError::UnknownExternalTarget(_)) => issues.push((index, "quest")),
            Err(error) => return Err(format!("{error:?}")),
        }
        if issues.len() >= 20 {
            break;
        }
    }
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}
