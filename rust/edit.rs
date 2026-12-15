use scene_logic::edit::{Asset, AssetRef, Document, EditError};
use std::collections::BTreeMap;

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
