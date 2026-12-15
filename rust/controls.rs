use scene_logic::bindings::{BindingError, Control, Controls, InteractiveKind};
use std::collections::BTreeSet;

pub fn classify_buttons(input: &str) -> Result<String, String> {
    let identifiers: Vec<_> = input.lines().collect();
    let controls = Controls::new(identifiers.iter().map(|&name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }));
    let mut unique = Vec::new();
    let mut ambiguous = Vec::new();
    for name in identifiers.into_iter().collect::<BTreeSet<_>>() {
        let identifier: u32 = name.parse().map_err(|_| "Invalid button identifier")?;
        // Query the same lookup that checks authored external bindings.
        let classification = match controls.external_mapping([(name, ())], |_| true) {
            Ok(_) => &mut unique,
            Err(BindingError::AmbiguousControl(_)) => &mut ambiguous,
            Err(error) => return Err(format!("{error:?}")),
        };
        classification.push(identifier);
    }
    Ok(format!("[{unique:?},{ambiguous:?}]"))
}

pub fn validate_routes(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let integer = |value: Option<u64>| {
        value
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("Invalid route identifier")
    };
    let targets = request["targets"]
        .as_array()
        .ok_or("Invalid route targets")?;
    let names: Vec<_> = (0..targets.len()).map(|index| index.to_string()).collect();
    let buttons = request["buttons"]
        .as_array()
        .ok_or("Invalid route buttons")?;
    let controls = buttons
        .iter()
        .map(|value| {
            let index = integer(value.as_u64())? as usize;
            let name = names.get(index).ok_or("Invalid route button index")?;
            Ok(Control {
                name,
                kind: InteractiveKind::Button,
                root: false,
                has_transition: false,
            })
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let known = request["known"]
        .as_array()
        .ok_or("Invalid known route targets")?
        .iter()
        .map(|value| integer(value.as_u64()))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let controls = Controls::new(controls);
    let mut issues = Vec::new();
    for (index, (name, target)) in names.iter().zip(targets).enumerate() {
        let target = integer(target.as_u64())?;
        let exists = known.contains(&target);
        match controls.external_mapping([(name.as_str(), target)], |target| known.contains(target))
        {
            Ok(_) => {}
            Err(BindingError::MissingControl(_) | BindingError::AmbiguousControl(_)) => {
                issues.push(format!("[{index},\"button\"]"));
                if !exists {
                    issues.push(format!("[{index},\"quest\"]"));
                }
            }
            Err(BindingError::UnknownExternalTarget(_)) => {
                issues.push(format!("[{index},\"quest\"]"))
            }
            Err(error) => return Err(format!("{error:?}")),
        }
        if issues.len() >= 20 {
            break;
        }
    }
    Ok(format!("[{}]", issues.join(",")))
}
