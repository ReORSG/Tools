use crate::authoring::edit::{asset_edit_response, editable_scene};
use crate::presentation::scroll_policy::command_changes;
use scene_logic::document::{DocumentEditError, SceneDocument, scroll_commands};
use scene_logic::scroll::{ScrollViewport, membership_index};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub fn visual_index(input: &str) -> Result<String, String> {
    use scene_logic::document::DocumentLayoutError;
    use scene_logic::edit::Kind;
    use scene_logic::layout::LayoutError;

    let document: SceneDocument = scene_logic::json::parse(input)?;
    let layout = match document.layout() {
        Ok(layout) => layout,
        Err(DocumentLayoutError::Layout(LayoutError::InvalidLayer(layer))) => {
            return Ok(json!({"invalid_layer": layer}).to_string());
        }
        Err(DocumentLayoutError::InvalidShow(owner)) => {
            return Ok(json!({"invalid_show": owner.as_str()}).to_string());
        }
        Err(_) => return Ok("null".into()),
    };
    let records: serde_json::Map<String, Value> = layout
        .layers
        .iter()
        .map(|reference| {
            let events = layout.nodes[reference].data.get("events");
            let record = match (reference.parts().0, events) {
                (Kind::Button, Some(events)) => json!({"events": events}),
                _ => json!({}),
            };
            (reference.as_str().to_owned(), record)
        })
        .collect();
    Ok(json!({"records": records}).to_string())
}

pub fn config_checks(input: &str) -> Result<String, String> {
    type Sizes = Vec<(String, [f64; 2])>;
    type Groups = Vec<(String, Vec<String>)>;
    let (sizes, references, groups): (Sizes, Vec<String>, Groups) =
        scene_logic::json::parse(input)?;
    let invalid: Vec<_> = sizes
        .iter()
        .filter_map(|(name, size)| {
            ScrollViewport::new([0.0; 2], *size, [false; 2])
                .is_none()
                .then_some(name)
        })
        .collect();
    let references: BTreeSet<_> = references.iter().map(String::as_str).collect();
    let members: Vec<Vec<_>> = groups
        .iter()
        .map(|(_, members)| members.iter().map(String::as_str).collect())
        .collect();
    let membership = membership_index(
        &references,
        groups
            .iter()
            .zip(&members)
            .map(|((name, _), members)| (name.as_str(), members.as_slice())),
    )
    .ok();
    Ok(json!({"invalid_sizes": invalid, "membership": membership}).to_string())
}

pub fn edit_group(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let raw = &request["document"];
    let Some(document) = editable_scene(raw) else {
        return Ok("null".into());
    };
    let previous = match &request["previous"] {
        Value::Null => None,
        Value::String(name) => Some(name.as_str()),
        _ => return Err("InvalidScrollGroup".into()),
    };
    let result = match (previous, &request["replacement"], &request["settings"]) {
        (_, Value::String(name), settings @ Value::Object(_)) => {
            document.set_scroll_group(previous, name, settings.clone())
        }
        (Some(previous), Value::Null, Value::Null) => document.remove_scroll_group(previous),
        _ => return Err("InvalidScrollGroup".into()),
    };
    if matches!(&result, Err(DocumentEditError::Group(_))) {
        // Preserve the draft repair path only when the original graph already fails validation.
        let valid_baseline = document
            .layout()
            .is_ok_and(|layout| document.visibility_graph(&layout).is_ok());
        if !valid_baseline {
            return Ok("null".into());
        }
    }
    asset_edit_response(raw, result)
}

pub fn action_issues(input: &str) -> Result<String, String> {
    type Button = (String, Option<String>, Value);
    let (groups, buttons): (Vec<String>, Vec<Button>) = scene_logic::json::parse(input)?;
    let visible = groups.iter().map(|name| (name.as_str(), false)).collect();
    let mut issues = Vec::new();
    for (reference, source, button) in &buttons {
        if let Err(issue) = command_changes(&visible, source.as_deref(), button) {
            issues.push(json!([reference, issue]));
        }
    }
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}

pub fn event_plan(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let previous = request["previous"].as_str().ok_or("InvalidScrollGroup")?;
    let replacement = request["replacement"].as_str();
    if !request["replacement"].is_null() && replacement.is_none() {
        return Err("InvalidScrollGroup".into());
    }
    let raw_events = request["events"].as_array().ok_or("InvalidScrollEvents")?;
    let mut buttons = Vec::new();
    let mut order = Vec::new();
    let mut slots = Vec::new();
    for (index, event) in raw_events.iter().enumerate() {
        if event["group"].as_str() != Some(previous) {
            continue;
        }
        let record = format!(r#"{{"events":[{event}]}}"#);
        let parsed = scene_logic::json::parse_value(&record)?;
        if scroll_commands(&parsed).is_err() {
            continue;
        }
        let key = format!("slot{index}");
        buttons.push(format!(r#""{key}":{record}"#));
        order.push(format!(r#""ui.button.{key}""#));
        slots.push((index, key));
    }
    // Project the event slots only. The editor owns viewport dimensions and
    // group membership, whose existing limits differ from the runtime's.
    let settings =
        r#"{"px":0,"py":0,"width":1,"height":1,"scroll_x":true,"scroll_y":true,"members":[]}"#;
    let registry = buttons.join(",");
    let order = order.join(",");
    let previous_json = &request["previous"];
    let document: SceneDocument = scene_logic::json::parse(&format!(
        r#"{{"version":2,"scene":"scroll_edit",
        "assets":{{"bgm":{{}},"se":{{}},"background":{{}},"animation":{{}},
        "ui":{{"image":{{}},"window":{{}},"toggle button":{{}},"button":{{{registry}}}}}}},
        "asset_order":[{order}],"critical":[],"prefetch":[],"scroll_groups":{{{previous_json}:{settings}}}}}"#
    ))?;
    let updated = match replacement {
        Some(name) => document.set_scroll_group(
            Some(previous),
            name,
            scene_logic::json::parse_value(settings)?,
        ),
        None => document.remove_scroll_group(previous),
    }
    .map_err(|error| format!("{error:?}"))?;
    let changed = slots
        .into_iter()
        .filter_map(|(index, key)| {
            (document.assets.ui.button[&key]["events"] != updated.assets.ui.button[&key]["events"])
                .then_some(index)
        })
        .collect::<Vec<_>>();
    Ok(format!("{changed:?}"))
}
