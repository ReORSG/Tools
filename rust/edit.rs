use scene_logic::asset::PathUse;
use scene_logic::document::{DocumentEditError, ImageState, SceneDocument, WindowBinding};
use scene_logic::edit::{Asset, AssetRef, Document, EditError, Kind};
use scene_logic::transition::SceneName;
use scene_logic::uv::TextureSize;
use scene_logic::window::OutputLimits;
use std::collections::{BTreeMap, BTreeSet};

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
        let limits = OutputLimits {
            max_side: integer(request["max_side"].as_u64())?,
            max_pixels: request["max_pixels"]
                .as_u64()
                .ok_or("Invalid output limit")?,
        };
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
    let next = document.rename_asset(&source, name).map(|mut next| {
        let (kind, old_name) = source.parts();
        if kind == Kind::Se {
            update_background_sounds(&mut next, Some(name), |sound| sound == old_name);
        }
        next
    });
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
    let next = document
        .delete_assets(&selected, &initial_choices)
        .map(|mut next| {
            update_background_sounds(&mut next, None, |sound| {
                AssetRef::new(Kind::Se, sound)
                    .is_some_and(|reference| selected.contains(&reference))
            });
            next
        });
    asset_edit_response(raw, next)
}

// The currently pinned SceneLogic updates root and embedded control sounds.
// Its successor also covers the nested background button field.
fn update_background_sounds(
    document: &mut SceneDocument,
    replacement: Option<&str>,
    selected: impl Fn(&str) -> bool,
) {
    for background in document.assets.background.values_mut() {
        let Some(button) = background
            .get_mut("button")
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        if !button
            .get("se")
            .and_then(serde_json::Value::as_str)
            .is_some_and(&selected)
        {
            continue;
        }
        if let Some(name) = replacement {
            button.insert("se".into(), name.into());
        } else {
            button.remove("se");
        }
    }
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
