use scene_logic::bindings::{BindingError, Control, Controls, InteractiveKind};
use scene_logic::document::wire_control_index;
use scene_logic::migration::{DocumentUpgradeError, upgrade_document_with_limit};
use std::collections::BTreeSet;

pub fn quest_scene_buttons(input: &str, limit: usize) -> Result<String, String> {
    // The shared v2 pass-through parser checks duplicate keys at the Tools file limit.
    let (mut document, upgraded) =
        upgrade_document_with_limit(input, limit).map_err(|error| match error {
            DocumentUpgradeError::Json(error) if error.starts_with("duplicate JSON key") => {
                format!("SceneのJSONキーが重複しています。 {error}")
            }
            other => format!("{other:?}"),
        })?;
    if upgraded || document["scene"] != "quest_select" {
        return Err("quest_selectのScene v2原本が必要です。".into());
    }
    let ui = document["assets"]["ui"]
        .as_object_mut()
        .ok_or("quest_selectのボタン定義が不正です。")?;
    let button = serde_json::from_value(
        ui.remove("button")
            .ok_or("quest_selectのボタン定義が不正です。")?,
    )
    .map_err(|error| error.to_string())?;
    let toggle = ui
        .remove("toggle button")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let controls = wire_control_index(&button, &toggle).map_err(|error| format!("{error:?}"))?;
    let names = controls.button_names();
    serde_json::to_string(&[names.unique, names.ambiguous]).map_err(|error| error.to_string())
}

pub fn classify_buttons(input: &str) -> Result<String, String> {
    let identifiers: Vec<String> =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    if identifiers.iter().any(|name| name.trim().is_empty()) {
        return Err(format!("{:?}", BindingError::EmptyKey));
    }
    let names = route_controls(&identifiers).button_names();
    serde_json::to_string(&[names.unique, names.ambiguous]).map_err(|error| error.to_string())
}

fn route_controls(buttons: &[String]) -> Controls<'_> {
    Controls::new(buttons.iter().map(|name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }))
}

pub fn validate_routes(input: &str) -> Result<String, String> {
    type RouteRequest = (Vec<(String, u32)>, Vec<String>, BTreeSet<u32>);
    let (rows, buttons, known): RouteRequest =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let controls = route_controls(&buttons);
    let mut references = BTreeSet::new();
    if let Some((name, _)) = rows
        .iter()
        .find(|(name, _)| !references.insert(name.as_str()))
    {
        return Err(format!("{:?}", BindingError::DuplicateKey(name)));
    }
    let mut issues = Vec::new();
    for (index, (name, target)) in rows.iter().enumerate() {
        match controls.external_button(name) {
            Ok(_) => {}
            Err(BindingError::MissingControl(_) | BindingError::AmbiguousControl(_)) => {
                issues.push((index, "button"))
            }
            Err(error) => return Err(format!("{error:?}")),
        }
        if !known.contains(target) {
            issues.push((index, "quest"));
        }
        if issues.len() >= 20 {
            break;
        }
    }
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}
