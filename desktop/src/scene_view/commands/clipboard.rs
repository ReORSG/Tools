use scene_logic::document::{OverlayCommand, SceneDocument, button_overlay_commands};
use scene_logic::edit::{AssetRef, Kind};
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::scene_view) struct Clipboard {
    source: SceneDocument,
    roots: BTreeSet<AssetRef>,
    step: u32,
}

impl Clipboard {
    pub(in crate::scene_view) fn capture(
        scene: &SceneDocument,
        roots: &BTreeSet<AssetRef>,
    ) -> Result<Self, String> {
        let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
        if roots.is_empty()
            || roots.iter().any(|reference| {
                !layout.layers.contains(reference) || layout.nodes[reference].owner.is_some()
            })
        {
            return Err("Select placed root assets to copy".into());
        }
        Ok(Self {
            source: scene.clone(),
            roots: roots.clone(),
            step: 0,
        })
    }

    pub(in crate::scene_view) fn paste(
        &mut self,
        scene: &SceneDocument,
    ) -> Result<(SceneDocument, BTreeSet<AssetRef>), String> {
        let source = self.source.layout().map_err(|error| format!("{error:?}"))?;
        let destination = scene.layout().map_err(|error| format!("{error:?}"))?;
        let mut taken: BTreeSet<_> = destination.nodes.keys().cloned().collect();
        let mut names = BTreeMap::new();
        let mut selected = BTreeSet::new();
        let cross_scene = self.source.scene != scene.scene;
        for reference in &source.layers {
            let mut owner = Some(reference);
            while let Some(current) = owner {
                if self.roots.contains(current) {
                    break;
                }
                owner = source.nodes[current].owner.as_ref();
            }
            if owner.is_none() {
                continue;
            }
            let (kind, name) = reference.parts();
            let copied = if cross_scene && taken.insert(reference.clone()) {
                reference.clone()
            } else {
                (2..=10_000)
                    .filter_map(|index| AssetRef::new(kind, &format!("{name}_{index}")))
                    .find(|candidate| taken.insert(candidate.clone()))
                    .ok_or("No available asset name")?
            };
            names.insert(reference.clone(), copied.parts().1.to_owned());
            if self.roots.contains(reference) {
                selected.insert(copied);
            }
        }
        let step = self
            .step
            .checked_add(1)
            .ok_or("Paste count limit exceeded")?;
        // Match the existing editor's 32 logical-pixel displacement for each paste.
        let distance = if cross_scene {
            0.0
        } else {
            f64::from(step) * 32.0
        };
        let mut next = scene
            .copy_roots(&self.source, &self.roots, &names, [distance, -distance])
            .map_err(|error| format!("{error:?}"))?;
        if !cross_scene {
            place_above_sources(&mut next, &names)?;
        }
        let mut required = BTreeSet::new();
        for reference in names.keys() {
            if reference.parts().0 == Kind::Button {
                for command in button_overlay_commands(source.nodes[reference].data)? {
                    if let OverlayCommand::Open(name) = command {
                        required.insert(name.as_str());
                    }
                }
            }
        }
        for name in &self.source.overlays {
            if required.contains(name.as_str()) && !next.overlays.contains(name) {
                if name == &next.scene {
                    return Err(format!("{name}: cyclic overlay Scene reference"));
                }
                next.overlays.push(name.clone());
            }
        }
        self.step = step;
        Ok((next, selected))
    }
}

fn place_above_sources(
    scene: &mut SceneDocument,
    names: &BTreeMap<AssetRef, String>,
) -> Result<(), String> {
    let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
    let positions: BTreeMap<_, _> = layout
        .layers
        .iter()
        .enumerate()
        .map(|(index, reference)| (reference, index))
        .collect();
    let mut adjacent = BTreeMap::new();
    let mut moved = BTreeSet::new();
    for (source, name) in names {
        let copy = AssetRef::new(source.parts().0, name).ok_or("Invalid copied asset")?;
        if let (Some(&source), Some(&copy)) = (positions.get(source), positions.get(&copy)) {
            adjacent.insert(source, copy);
            moved.insert(copy);
        }
    }
    // Iterate back-to-front, inserting each surviving source's copy immediately after it.
    let order = (0..layout.layers.len())
        .filter(|index| !moved.contains(index))
        .flat_map(|index| std::iter::once(index).chain(adjacent.get(&index).copied()));
    let mut new_positions = vec![0; layout.layers.len()];
    let mut roots = Vec::with_capacity(scene.asset_order.len());
    for (new, old) in order.enumerate() {
        new_positions[old] = new;
        let reference = &layout.layers[old];
        if layout.nodes[reference].owner.is_none() {
            roots.push(reference.as_str().to_owned());
        }
    }
    scene.asset_order = roots;
    // Show events store absolute indices into the full order, including embedded assets.
    let ui = &mut scene.assets.ui;
    for control in ui.toggle.values_mut().chain(ui.cycle.values_mut()) {
        remap_embedded_layers(control, &new_positions);
    }
    scene.layout().map_err(|error| format!("{error:?}"))?;
    Ok(())
}

fn remap_embedded_layers(value: &mut serde_json::Value, positions: &[usize]) {
    if let Some(states) = value
        .get_mut("states")
        .and_then(serde_json::Value::as_array_mut)
    {
        for state in states {
            remap_embedded_layers(state, positions);
        }
    }
    if let Some(events) = value
        .get_mut("events")
        .and_then(serde_json::Value::as_array_mut)
    {
        for event in events {
            if event["type"] != "show" {
                continue;
            }
            let asset = &mut event["asset"];
            if let Some(position) = asset["layer"]
                .as_u64()
                .and_then(|old| positions.get(old as usize))
            {
                asset["layer"] = (*position).into();
            }
            remap_embedded_layers(&mut asset["data"], positions);
        }
    }
}
