use scene_logic::edit::AssetRef;
use std::collections::{BTreeMap, BTreeSet};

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
    let scene = super::parse_edit_scene(raw)?;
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
    let destination = super::parse_edit_scene(&request["document"])?;
    let snapshot = super::parse_edit_scene(&request["snapshot"])?;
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
