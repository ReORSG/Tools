use scene_logic::document::{SceneDocument, scroll_commands};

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
