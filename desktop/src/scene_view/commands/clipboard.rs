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
