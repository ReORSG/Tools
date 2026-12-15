use scene_logic::{document::scroll_commands, scroll::apply_group_commands};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn command_changes<'a>(
    visible: &BTreeMap<&'a str, bool>,
    source: Option<&str>,
    button: &'a Value,
) -> Result<BTreeMap<&'a str, bool>, String> {
    let commands = scroll_commands(button)?;
    let mut changes = BTreeMap::new();
    apply_group_commands(visible, &mut changes, source, &commands)
        .map_err(|error| format!("{error:?}"))?;
    Ok(changes)
}
