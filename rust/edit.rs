use scene_logic::asset::PathUse;
use scene_logic::document::{
    DocumentEditError, ImageState, SceneDocument, ToggleGrouping, WindowBinding,
};
use scene_logic::edit::{Asset, AssetRef, Document, EditError, Kind};
use scene_logic::geometry::{SCENE_HEIGHT, SCENE_WIDTH};
use scene_logic::layout::LoadingFlags;
use scene_logic::transition::SceneName;
use scene_logic::uv::TextureSize;
use scene_logic::visibility::{Graph, Node, Toggle, ToggleEvent};
use scene_logic::window::OutputLimits;
use std::collections::{BTreeMap, BTreeSet};

pub fn insert_root(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let reference = request["reference"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("Invalid insertion reference")?;
    let raw = &request["document"];
    let scene = SceneDocument::from_value(raw.clone(), None)?;
    let next = scene
        .insert_root(
            &reference,
            request["record"].clone(),
            LoadingFlags::default(),
        )
        .map_err(|error| format!("{error:?}"))?;
    let layout = next.layout().map_err(|error| format!("{error:?}"))?;
    let inserted = layout.nodes.get(&reference).ok_or("Missing insertion")?;
    Ok(serde_json::json!({"record": inserted.data, "asset_order": next.asset_order}).to_string())
}

pub fn plan_show_image(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let references: Vec<String> = serde_json::from_value(request["references"].clone())
        .map_err(|_| "Invalid draft asset references")?;
    let previous: Vec<String> = serde_json::from_value(request["previous"].clone())
        .map_err(|_| "Invalid original asset references")?;
    let events = request["event_count"]
        .as_u64()
        .ok_or("Invalid event count")?;
    scene_logic::document::image_source(&request["source"], PathUse::Authoring, false)
        .map_err(|error| format!("{error:?}"))?;
    let mut source = request["source"]
        .as_object()
        .cloned()
        .ok_or("Invalid image source")?;
    let taken: BTreeSet<_> = references
        .iter()
        .chain(&previous)
        .map(|reference| AssetRef::parse(reference).ok_or("Invalid draft asset reference"))
        .collect::<Result<_, _>>()?;
    let start = events.checked_add(1).ok_or("Event count exhausted")?;
    let end = start
        .checked_add(u64::try_from(taken.len()).map_err(|_| "Too many draft assets")?)
        .ok_or("Event count exhausted")?;
    let name = (start..=end)
        .map(|number| format!("popup_{number}"))
        .find(|name| {
            AssetRef::new(Kind::Image, name).is_some_and(|reference| !taken.contains(&reference))
        })
        .ok_or("No available embedded image name")?;
    for (key, value) in [("px", 0), ("py", 0), ("sx", 1), ("sy", 1), ("rotate", 0)] {
        source.insert(key.into(), value.into());
    }
    Ok(serde_json::json!({"type":"show","asset":{"group":"image","name":name,"layer":references.len(),
        "data":source,"critical":false,"prefetch":false}}).to_string())
}

pub fn plan_event_layers(input: &str) -> Result<String, String> {
    let (previous, draft): (Vec<String>, Vec<String>) = scene_logic::json::parse(input)?;
    let previous_refs: BTreeSet<_> = previous.iter().map(String::as_str).collect();
    let draft_refs: BTreeSet<_> = draft.iter().map(String::as_str).collect();
    if draft_refs.len() != draft.len() || previous_refs.len() != previous.len() {
        return Err("追加表示のアセット名が重複しています。".into());
    }
    let removed: Vec<_> = previous
        .iter()
        .filter(|reference| !draft_refs.contains(reference.as_str()))
        .collect();
    let added: Vec<_> = draft
        .iter()
        .filter(|reference| !previous_refs.contains(reference.as_str()))
        .collect();
    // Changing event registration order must not move existing visual layers.
    // New children append above the surviving layers in their draft order.
    let ordered: Vec<_> = previous
        .iter()
        .filter(|reference| draft_refs.contains(reference.as_str()))
        .chain(added.iter().copied())
        .collect();
    Ok(
        serde_json::json!({"removed":removed,"added": !added.is_empty(),"ordered":ordered})
            .to_string(),
    )
}

pub fn plan_reference_event(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let roots: Vec<String> =
        serde_json::from_value(request["roots"].clone()).map_err(|_| "Invalid root references")?;
    let owner = request["owner"].as_str().ok_or("Invalid event owner")?;
    let kind = AssetRef::parse(owner)
        .ok_or("Invalid event owner")?
        .parts()
        .0;
    if !roots.iter().any(|reference| reference == owner)
        || !matches!(kind, Kind::Button | Kind::Toggle)
    {
        return Err("Invalid event owner".into());
    }
    let groups = request["groups"]
        .as_object()
        .ok_or("Invalid scroll groups")?;
    let members: Vec<Vec<&str>> = groups
        .values()
        .map(|group| {
            group["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|member| member.as_str().filter(|name| *name == owner))
                .collect()
        })
        .collect();
    let membership = scene_logic::scroll::membership_index(
        &BTreeSet::from([owner]),
        groups
            .keys()
            .zip(&members)
            .map(|(name, members)| (name.as_str(), members.as_slice())),
    )
    .map_err(|error| format!("{error:?}"))?;
    let source_group = membership.get(owner).copied();
    let mut events = request["events"]
        .as_array()
        .cloned()
        .ok_or("Invalid events")?;
    let event_type = request["type"].as_str().ok_or("Invalid event type")?;
    let target = request["target"].as_str().ok_or("Invalid event target")?;
    let event = match event_type {
        "hide" | "show_existing" => serde_json::json!({"type":event_type,"target":target}),
        "show_scroll_group" | "hide_scroll_group" | "toggle_scroll_group" => {
            serde_json::json!({"type":event_type,"group":target})
        }
        _ => return Err("Invalid event type".into()),
    };
    events.push(event.clone());
    match kind {
        Kind::Button => {
            let visible = groups.keys().map(|name| (name.as_str(), false)).collect();
            super::scroll_policy::command_changes(
                &visible,
                source_group,
                &serde_json::json!({"events":events}),
            )?;
        }
        Kind::Toggle => validate_toggle_reference_events(
            &roots,
            owner,
            source_group,
            groups.keys().map(String::as_str).collect(),
            &events,
        )?,
        _ => unreachable!("validated owner kind"),
    }
    Ok(event.to_string())
}

fn validate_toggle_reference_events<'a>(
    roots: &'a [String],
    owner: &'a str,
    source_group: Option<&'a str>,
    groups: BTreeSet<&'a str>,
    events: &'a [serde_json::Value],
) -> Result<(), String> {
    let mut nodes = BTreeMap::new();
    for reference in roots {
        let kind = AssetRef::parse(reference)
            .ok_or("Invalid root reference")?
            .parts()
            .0;
        if !matches!(
            kind,
            Kind::Image | Kind::Button | Kind::Toggle | Kind::Window | Kind::Animation
        ) || nodes.insert(reference.as_str(), Node::default()).is_some()
        {
            return Err("Invalid root references".into());
        }
    }
    let actions = events
        .iter()
        .filter(|event| event["type"] != "show")
        .map(|event| {
            match event["type"].as_str() {
                Some("hide") => event["target"].as_str().map(ToggleEvent::Hide),
                Some("show_existing") => event["target"].as_str().map(ToggleEvent::ShowExisting),
                Some("show_scroll_group") => event["group"].as_str().map(ToggleEvent::ShowGroup),
                _ => None,
            }
            .ok_or("Invalid toggle event")
        })
        .collect::<Result<Vec<_>, _>>()?;
    nodes.insert(
        owner,
        Node {
            scroll_group: source_group,
            toggle: Some(Toggle {
                initial_on: false,
                exclusive_group: None,
                events: &actions,
            }),
            ..Node::default()
        },
    );
    Graph::new(nodes, groups).map_err(|error| format!("{error:?}"))?;
    Ok(())
}

pub fn edit_root_loading(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let mut scene = SceneDocument::from_value(request["document"].clone(), None)?;
    let reference = request["reference"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("Invalid loading reference")?;
    let enabled = request["enabled"].as_bool().ok_or("Invalid loading flag")?;
    let mut flags = LoadingFlags {
        critical: scene.critical.iter().any(|item| item == reference.as_str()),
        prefetch: scene.prefetch.iter().any(|item| item == reference.as_str()),
    };
    match request["flag"].as_str() {
        Some("critical") => flags.critical = enabled,
        Some("prefetch") => flags.prefetch = enabled,
        _ => return Err("Invalid loading flag".into()),
    }
    set_root_loading(&mut scene, &reference, flags)?;
    Ok(serde_json::json!({"critical": scene.critical, "prefetch": scene.prefetch}).to_string())
}

pub(crate) fn set_root_loading(
    scene: &mut SceneDocument,
    reference: &AssetRef,
    flags: LoadingFlags,
) -> Result<(), String> {
    for (refs, enabled) in [
        (&mut scene.critical, flags.critical),
        (&mut scene.prefetch, flags.prefetch),
    ] {
        if enabled && !refs.iter().any(|item| item == reference.as_str()) {
            refs.push(reference.as_str().to_owned());
        } else if !enabled {
            refs.retain(|item| item != reference.as_str());
        }
    }
    let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
    if layout
        .nodes
        .get(reference)
        .is_none_or(|node| node.owner.is_some())
    {
        return Err("Invalid root loading reference".into());
    }
    Ok(())
}

pub fn insert_exclusive_toggles(input: &str) -> Result<String, String> {
    const MAX_TOGGLES: u64 = 12;
    const SPACING: f64 = 144.0;
    let request = scene_logic::json::parse_value(input)?;
    let mut scene = SceneDocument::from_value(request["document"].clone(), None)?;
    let group = request["group"].as_str().ok_or("Invalid toggle group")?;
    let prefix = request["prefix"].as_str().ok_or("Invalid toggle prefix")?;
    let count = request["count"]
        .as_u64()
        .filter(|count| (2..=MAX_TOGGLES).contains(count))
        .ok_or("Invalid toggle count")?;
    let initial = request["initial"]
        .as_u64()
        .filter(|initial| (1..=count).contains(initial))
        .ok_or("Invalid initial toggle")?;
    let [px, py]: [f64; 2] = serde_json::from_value(request["position"].clone())
        .map_err(|_| "Invalid toggle position")?;
    let source = &request["source"];
    if !source.is_object() || prefix.is_empty() || group.is_empty() {
        return Err("Invalid toggle creation input".into());
    }
    if scene
        .assets
        .ui
        .toggle
        .values()
        .any(|record| record["group"] == group)
    {
        return Err("Toggle group already exists".into());
    }
    let names: Vec<_> = (1..=count)
        .map(|number| format!("{prefix}_{number}"))
        .collect();
    // Center the row on the requested position: x = px + (i - (count - 1) / 2) * spacing.
    for (index, name) in names.iter().enumerate() {
        let reference = AssetRef::new(Kind::Toggle, name).ok_or("Invalid toggle name")?;
        let x = px + (index as f64 - (count as f64 - 1.0) / 2.0) * SPACING;
        let record = serde_json::json!({
            "px": round_editor_coordinate(x, SCENE_WIDTH),
            "py": round_editor_coordinate(py, SCENE_HEIGHT),
            "sx": 1, "sy": 1, "rotate": 0, "default": "off",
            "state": {"off": source, "on": source},
        });
        scene = scene
            .insert_root(&reference, record, LoadingFlags::default())
            .map_err(|error| format!("{error:?}"))?;
    }
    let selected = &names[(initial - 1) as usize];
    let next = scene
        .configure_toggle_group(
            &names.iter().map(String::as_str).collect(),
            ToggleGrouping::Exclusive {
                group,
                initial: selected,
            },
            &BTreeMap::new(),
        )
        .map_err(|error| format!("{error:?}"))?;
    let records: Vec<_> = names
        .iter()
        .map(|name| (name, &next.assets.ui.toggle[name]))
        .collect();
    Ok(serde_json::json!({"records": records, "asset_order": next.asset_order, "initial": selected}).to_string())
}

fn round_editor_coordinate(value: f64, extent: f64) -> i64 {
    let clamped = value.clamp(-extent / 2.0, extent / 2.0);
    // Math.round rounds negative half-integers toward positive infinity.
    let rounded = if clamped.fract() == -0.5 {
        clamped.ceil()
    } else {
        clamped.round()
    };
    rounded as i64
}

pub fn convert_root(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = request["source"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("Invalid conversion source")?;
    let destination = match request["destination"].as_str() {
        Some("image") => Kind::Image,
        Some("button") => Kind::Button,
        Some("toggle button") => Kind::Toggle,
        Some("window") => Kind::Window,
        _ => return Err("Invalid conversion destination".into()),
    };
    let state = match request["state"].as_str() {
        Some("idle" | "off") => Some(ImageState::Idle),
        Some("on push" | "on") => Some(ImageState::Pressed),
        None if request["state"].is_null() => None,
        _ => return Err("Invalid conversion state".into()),
    };
    let choices = request["initial_choices"]
        .as_object()
        .ok_or("Invalid initial toggle choices")?
        .iter()
        .map(|(group, name)| {
            Ok((
                group.clone(),
                name.as_str()
                    .ok_or("Invalid initial toggle name")?
                    .to_owned(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let raw = &request["document"];
    let name = raw["scene"]
        .as_str()
        .and_then(SceneName::new)
        .ok_or("Invalid Scene name")?;
    let scene = SceneDocument::parse(&raw.to_string(), name)?;
    let next = if destination == Kind::Window {
        let integer = |value: Option<u64>| {
            value
                .and_then(|value| u32::try_from(value).ok())
                .ok_or("Invalid window conversion dimensions")
        };
        let texture = TextureSize::new(
            integer(request["texture"][0].as_u64())?,
            integer(request["texture"][1].as_u64())?,
        )
        .ok_or("Invalid texture size")?;
        let limits = OutputLimits::UNBOUNDED;
        let binding = WindowBinding::parse(&request["window"], PathUse::Authoring, limits)
            .map_err(|error| format!("{error:?}"))?;
        scene.convert_image_to_window(&source, texture, binding.window, limits)
    } else {
        scene.convert_visual_asset(&source, destination, state, &choices)
    }
    .map_err(|error| format!("{error:?}"))?;
    let mut plan = raw.clone();
    plan["assets"]["ui"]["image"] = next.assets.ui.image.into_iter().collect();
    plan["assets"]["ui"]["button"] = next.assets.ui.button.into_iter().collect();
    plan["assets"]["ui"]["toggle button"] = next.assets.ui.toggle.into_iter().collect();
    plan["assets"]["ui"]["window"] = next.assets.ui.window.into_iter().collect();
    plan["asset_order"] = next.asset_order.into();
    plan["critical"] = next.critical.into();
    plan["prefetch"] = next.prefetch.into();
    plan["scroll_groups"] = next.scroll_groups.into_iter().collect();
    Ok(plan.to_string())
}

pub fn duplicate_root(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = request["source"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("Invalid duplication source")?;
    let name = request["name"].as_str().ok_or("Invalid duplication name")?;
    let destination = AssetRef::new(source.parts().0, name).ok_or("Invalid duplication name")?;
    let child_names = request["children"]
        .as_object()
        .ok_or("Invalid duplication child names")?
        .iter()
        .map(|(reference, name)| {
            Ok((
                AssetRef::parse(reference).ok_or("Invalid duplication child")?,
                name.as_str()
                    .ok_or("Invalid duplication child name")?
                    .to_owned(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let raw = &request["document"];
    let scene = raw["scene"]
        .as_str()
        .and_then(SceneName::new)
        .ok_or("Invalid Scene name")?;
    let scene = SceneDocument::parse(&raw.to_string(), scene)?;
    let duplicate = scene
        .duplicate_asset(&source, name, &child_names)
        .map_err(|error| format!("{error:?}"))?;
    let layout = duplicate.layout().map_err(|error| format!("{error:?}"))?;
    let copy = layout.nodes.get(&destination).ok_or("Missing duplicate")?;
    Ok(serde_json::json!({
        "record": copy.data,
        "asset_order": duplicate.asset_order,
        "scroll_groups": duplicate.scroll_groups,
    })
    .to_string())
}

pub fn paste_roots(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let parse_scene = |value: &serde_json::Value| {
        let name = value["scene"]
            .as_str()
            .and_then(SceneName::new)
            .ok_or("Invalid Scene name")?;
        SceneDocument::parse(&value.to_string(), name)
    };
    let destination = parse_scene(&request["document"])?;
    let snapshot = parse_scene(&request["snapshot"])?;
    let roots = request["roots"]
        .as_array()
        .ok_or("Invalid clipboard roots")?
        .iter()
        .map(|reference| {
            reference
                .as_str()
                .and_then(AssetRef::parse)
                .ok_or("Invalid clipboard root")
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let names = request["names"]
        .as_object()
        .ok_or("Invalid clipboard names")?
        .iter()
        .map(|(reference, name)| {
            Ok((
                AssetRef::parse(reference).ok_or("Invalid clipboard reference")?,
                name.as_str().ok_or("Invalid clipboard name")?.to_owned(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let offset: [f64; 2] = serde_json::from_value(request["offset"].clone())
        .map_err(|_| "Invalid clipboard offset")?;
    let next = destination
        .copy_roots(&snapshot, &roots, &names, offset)
        .map_err(|error| format!("{error:?}"))?;
    serde_json::to_string(&next).map_err(|error| error.to_string())
}

pub fn reorder_roots(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let owners = request["owners"].as_array().ok_or("Invalid layers")?;
    let reference =
        |index: usize| AssetRef::new(Kind::Image, &index.to_string()).ok_or("Invalid layer index");
    let layers = (0..owners.len())
        .map(reference)
        .collect::<Result<Vec<_>, _>>()?;
    let mut assets = BTreeMap::new();
    for (index, owner) in owners.iter().enumerate() {
        let owner = if owner.is_null() {
            None
        } else {
            let owner_index = owner
                .as_u64()
                .and_then(|index| usize::try_from(index).ok())
                .filter(|owner| *owner != index)
                .ok_or("Invalid layer owner")?;
            Some(
                layers
                    .get(owner_index)
                    .ok_or("Invalid layer owner")?
                    .clone(),
            )
        };
        assets.insert(
            layers[index].clone(),
            Asset {
                payload: index,
                owner,
                targets: Vec::new(),
            },
        );
    }
    let document = Document {
        assets,
        layers,
        critical: Vec::new(),
        prefetch: Vec::new(),
        scroll_members: BTreeMap::new(),
    };
    let order = document.layers().map_err(|error| format!("{error:?}"))?;
    let mut roots: Vec<_> = order
        .roots
        .iter()
        .map(|root| document.assets[*root].payload)
        .collect();
    let index = |key: &str| {
        request[key]
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < roots.len())
            .ok_or("Invalid root layer index")
    };
    let (from, to) = (index("from")?, index("to")?);
    let moved = roots.remove(from);
    roots.insert(to, moved);
    let mut roots = roots.into_iter();
    let reordered = document
        .layers
        .iter()
        .map(|entry| {
            order
                .embedded
                .get(entry)
                .copied()
                .or_else(|| roots.next())
                .ok_or("Invalid root layer order")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{reordered:?}"))
}

pub fn rename_scene_asset(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = request["source"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("InvalidSource")?;
    let name = request["name"].as_str().ok_or("InvalidTarget")?;
    let raw = &request["document"];
    let Some(document) = editable_scene(raw) else {
        return Ok("null".into());
    };
    let next = document.rename_asset(&source, name);
    asset_edit_response(raw, next)
}

pub fn delete_scene_assets(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let raw = &request["document"];
    let Some(document) = editable_scene(raw) else {
        return Ok("null".into());
    };
    let selected = request["selected"]
        .as_array()
        .ok_or("InvalidAssets")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .and_then(AssetRef::parse)
                .ok_or("InvalidAssetSelection")
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let initial_choices = serde_json::from_value(request["initial_choices"].clone())
        .map_err(|_| "InvalidInitialChoices")?;
    let next = document.delete_assets(&selected, &initial_choices);
    asset_edit_response(raw, next)
}

pub(crate) fn editable_scene(raw: &serde_json::Value) -> Option<SceneDocument> {
    let name = SceneName::new(raw["scene"].as_str()?)?;
    SceneDocument::parse(&raw.to_string(), name).ok()
}

pub(crate) fn asset_edit_response(
    raw: &serde_json::Value,
    result: Result<SceneDocument, DocumentEditError>,
) -> Result<String, String> {
    match result {
        Ok(next) => {
            let mut result = serde_json::to_value(next).map_err(|error| error.to_string())?;
            if raw.get("scroll_groups").is_some() && result.get("scroll_groups").is_none() {
                result["scroll_groups"] = serde_json::json!({});
            }
            Ok(result.to_string())
        }
        Err(DocumentEditError::Layout(_)) => Ok("null".into()),
        Err(DocumentEditError::Edit(EditError::NameCollision(_))) => Err("NameCollision".into()),
        Err(error) => Err(format!("{error:?}")),
    }
}

pub fn rename_references(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = request["source"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("InvalidSource")?;
    let name = request["name"].as_str().ok_or("InvalidTarget")?;
    let destination = AssetRef::new(source.parts().0, name).ok_or("InvalidTarget")?;
    let assets = request["assets"]
        .as_array()
        .ok_or("InvalidAssets")?
        .iter()
        .filter_map(|asset| asset.as_str().and_then(AssetRef::parse))
        .map(|reference| {
            (
                reference,
                Asset {
                    payload: (),
                    owner: None,
                    targets: Vec::new(),
                },
            )
        })
        .collect();
    // Model each reference slot in wire order. Only changed slots are sent back;
    // the editor retains the original objects and their numeric payloads.
    let (slots, layers): (Vec<_>, Vec<_>) = request["references"]
        .as_array()
        .ok_or("InvalidReferences")?
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            value
                .as_str()
                .and_then(AssetRef::parse)
                .map(|reference| (index, reference))
        })
        .unzip();
    let original = Document {
        assets,
        layers,
        critical: Vec::new(),
        prefetch: Vec::new(),
        scroll_members: BTreeMap::new(),
    };
    let renamed = original
        .rename(&source, destination)
        .map_err(|error| match error {
            EditError::NameCollision(_) => "NameCollision",
            _ => "InvalidSource",
        })?;
    let changed: Vec<_> = slots
        .into_iter()
        .zip(original.layers.iter().zip(&renamed.layers))
        .filter_map(|(index, (old, new))| (old != new).then_some(index))
        .collect();
    Ok(format!("{changed:?}"))
}

pub fn delete_plan(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let entries = request["entries"].as_array().ok_or("InvalidAssets")?;
    let mut assets = BTreeMap::new();
    let mut roots = BTreeSet::new();
    let mut layers = Vec::new();
    // An unsaved draft can contain equal authored names. Use occurrence IDs for
    // the owner edges so deleting one copy never deletes a surviving copy.
    let key =
        |index: usize| AssetRef::new(Kind::Image, &index.to_string()).ok_or("InvalidAssetIndex");
    for (index, entry) in entries.iter().enumerate() {
        let reference = key(index)?;
        let name = entry[0].as_str().ok_or("InvalidAssetReference")?;
        let owner = match entry[1].as_u64() {
            Some(index) => Some(key(
                usize::try_from(index).map_err(|_| "InvalidAssetOwner")?
            )?),
            None if entry[1].is_null() => None,
            None => return Err("InvalidAssetOwner".into()),
        };
        if entry[2].as_bool().ok_or("InvalidAssetSelection")? {
            roots.insert(reference.clone());
        }
        layers.push(reference.clone());
        assets.insert(
            reference,
            Asset {
                payload: (index, name),
                owner,
                targets: Vec::new(),
            },
        );
    }
    let document = Document {
        assets,
        layers,
        critical: Vec::new(),
        prefetch: Vec::new(),
        scroll_members: BTreeMap::new(),
    };
    if document.assets.values().any(|asset| {
        asset
            .owner
            .as_ref()
            .is_some_and(|owner| !document.assets.contains_key(owner))
    }) {
        return Err("InvalidAssetOwner".into());
    }
    let deletion = document
        .delete(&roots)
        .map_err(|error| format!("{error:?}"))?;
    let retained: BTreeSet<_> = deletion
        .document
        .assets
        .values()
        .map(|asset| asset.payload.1)
        .collect();
    let mut removed = Vec::new();
    let mut unlink = Vec::new();
    for reference in &document.layers {
        if deletion.removed.contains(reference) {
            let (index, name) = document.assets[reference].payload;
            removed.push(index);
            if !retained.contains(name) {
                unlink.push(index);
            }
        }
    }
    Ok(format!("[{removed:?},{unlink:?}]"))
}
