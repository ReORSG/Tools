use scene_logic::document::{SceneDocument, ToggleGrouping};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

struct ProjectedToggle<'a> {
    index: usize,
    key: String,
    group: Option<&'a str>,
    default: Option<&'a str>,
}

pub fn configure(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    configure_request(&request)
}

pub fn initial(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let items = request["toggles"]
        .as_array()
        .ok_or("InvalidToggleRegistry")?;
    let name = request["name"].as_str().ok_or("InvalidToggleName")?;
    let next = request["default"]
        .as_str()
        .filter(|value| matches!(*value, "on" | "off"))
        .ok_or("InvalidInitial")?;
    let names = registry_names(items)?;
    let index = *names.get(name).ok_or("InvalidToggleName")?;
    let record = &items[index][1];
    let group = record["group"].as_str().unwrap_or_default();
    if group.is_empty() || (next == "off" && record["default"] != "on") {
        return Ok(if record["default"] == next {
            "[]".into()
        } else {
            serde_json::json!([[index, "default", next]]).to_string()
        });
    }
    if next == "off" {
        return Err(
            "排他トグルでは必ず1つをONにします。別のトグルをONに切り替えてください。".into(),
        );
    }
    let members: Vec<_> = items
        .iter()
        .filter(|item| item[1]["group"] == group)
        .map(|item| &item[0])
        .collect();
    configure_request(
        &serde_json::json!({"toggles": items, "members": members, "group": group, "initial": name}),
    )
}

fn configure_request(request: &Value) -> Result<String, String> {
    let items = request["toggles"]
        .as_array()
        .ok_or("InvalidToggleRegistry")?;
    let names = registry_names(items)?;
    let selected = request["members"]
        .as_array()
        .ok_or("InvalidMembers")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .and_then(|name| names.get(name))
                .copied()
                .ok_or("InvalidMembers")
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let destination = request["group"].as_str().ok_or("InvalidGroup")?;
    let initial = if destination.is_empty() {
        None
    } else {
        Some(
            *request["initial"]
                .as_str()
                .and_then(|name| names.get(name))
                .ok_or("InvalidInitial")?,
        )
    };
    let old_group = |index: usize| items[index][1]["group"].as_str().unwrap_or("");
    let affected: BTreeSet<_> = selected
        .iter()
        .map(|&index| old_group(index))
        .filter(|group| !group.is_empty() && *group != destination)
        .collect();
    let mut positions = Vec::new();
    let mut fragments = Vec::new();
    let mut choices = BTreeMap::new();
    let mut survivor_counts = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let group = old_group(index);
        let member = selected.contains(&index);
        if !(member
            || affected.contains(group)
            || (!destination.is_empty() && group == destination))
        {
            continue;
        }
        let key = format!("t{index:010}");
        if affected.contains(group) && !member {
            choices
                .entry(group.to_owned())
                .or_insert_with(|| key.clone());
            *survivor_counts.entry(group).or_insert(0) += 1;
        }
        let default = if item[1]["default"] == "on" {
            "on"
        } else {
            "off"
        };
        let group_field = if group.is_empty() {
            String::new()
        } else {
            format!(",\"group\":{}", item[1]["group"])
        };
        fragments.push(format!(
            "\"{key}\":{{\"default\":\"{default}\"{group_field}}}"
        ));
        positions.push(ProjectedToggle {
            index,
            key,
            group: item[1]["group"].as_str().filter(|group| !group.is_empty()),
            default: item[1]["default"].as_str(),
        });
    }
    let document = projected_document(&positions, fragments)?;
    let members = positions
        .iter()
        .filter(|item| selected.contains(&item.index))
        .map(|item| item.key.as_str())
        .collect();
    let initial_key = initial.map(|index| format!("t{index:010}"));
    let grouping = initial_key
        .as_deref()
        .map_or(ToggleGrouping::Independent, |initial| {
            ToggleGrouping::Exclusive {
                group: destination,
                initial,
            }
        });
    let next = document
        .configure_toggle_group(&members, grouping, &choices)
        .map_err(|error| format!("{error:?}"))?;
    Ok(changes(
        positions,
        &next,
        &selected,
        &survivor_counts,
        initial.is_some(),
    ))
}

fn registry_names(items: &[Value]) -> Result<BTreeMap<&str, usize>, String> {
    let mut names = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let name = item[0].as_str().ok_or("InvalidToggleName")?;
        if !item[1].is_object() || names.insert(name, index).is_some() {
            return Err("InvalidToggleRegistry".into());
        }
    }
    Ok(names)
}

fn projected_document(
    positions: &[ProjectedToggle<'_>],
    fragments: Vec<String>,
) -> Result<SceneDocument, String> {
    // Only group metadata participates in this edit. Preserve the editor's
    // registry order when selecting the first surviving toggle as default.
    let registry = fragments.join(",");
    let order = positions
        .iter()
        .map(|item| format!("\"ui.toggle button.{}\"", item.key))
        .collect::<Vec<_>>()
        .join(",");
    scene_logic::json::parse(&format!(
        r#"{{"version":2,"scene":"group_edit",
        "assets":{{"bgm":{{}},"se":{{}},"background":{{}},"animation":{{}},
        "ui":{{"image":{{}},"button":{{}},"window":{{}},"toggle button":{{{registry}}}}}}},
        "asset_order":[{order}],"critical":[],"prefetch":[]}}"#
    ))
}

fn changes(
    positions: Vec<ProjectedToggle<'_>>,
    next: &SceneDocument,
    selected: &BTreeSet<usize>,
    survivor_counts: &BTreeMap<&str, usize>,
    exclusive: bool,
) -> String {
    let mut patches = Vec::new();
    for ProjectedToggle {
        index,
        key,
        group,
        default,
    } in positions
    {
        let updated = &next.assets.ui.toggle[&key];
        if group != updated["group"].as_str() {
            patches.push(format!("[{index},\"group\",{}]", updated["group"]));
        }
        let member = selected.contains(&index);
        let writes_default = (member && exclusive)
            || (!member
                && group
                    .and_then(|group| survivor_counts.get(group))
                    .is_some_and(|&count| count > 1));
        if writes_default && default != updated["default"].as_str() {
            patches.push(format!("[{index},\"default\",{}]", updated["default"]));
        }
    }
    format!("[{}]", patches.join(","))
}
