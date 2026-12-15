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
