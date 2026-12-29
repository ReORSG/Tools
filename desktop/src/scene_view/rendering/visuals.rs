use crate::scene_view::{
    AssetRef, BTreeMap, Document, FrameAsset, FrameLabel, Kind, LabelTexture, Ready, Value, egui,
    rendering::{placeholder, playback},
    scene,
};
use scene_logic::{
    document::{FrameAnimationPart, PreparedDocument},
    drawing::Rect,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::scene_view) struct Visuals {
    pub(in crate::scene_view) assets: BTreeMap<AssetRef, Ready>,
    pub(in crate::scene_view) labels: BTreeMap<AssetRef, Vec<Option<LabelTexture>>>,
    pub(in crate::scene_view) label_keys: BTreeMap<AssetRef, Value>,
    pub(in crate::scene_view) animations:
        BTreeMap<AssetRef, (Value, crate::animation_view::Animation)>,
    pub(in crate::scene_view) next_animation_texture: u32,
}

pub(in crate::scene_view) struct AnimationFrame {
    parts: BTreeMap<AssetRef, Vec<FrameAnimationPart>>,
    bounds: BTreeMap<AssetRef, Rect>,
}
pub(in crate::scene_view) struct FrameResources<'a> {
    pub assets: BTreeMap<AssetRef, FrameAsset<'a>>,
    pub labels: BTreeMap<AssetRef, Vec<Option<FrameLabel>>>,
    pub textures: BTreeMap<u32, egui::TextureId>,
    pub pixels: BTreeMap<u32, scene::Pixels>,
    pub animation_parts: BTreeMap<AssetRef, Vec<FrameAnimationPart>>,
}

impl Visuals {
    pub(in crate::scene_view) fn sample(
        &mut self,
        ui: &egui::Ui,
        document: &Document,
        status: &mut String,
        prepared: &PreparedDocument<'_>,
        visible: &BTreeSet<String>,
        (playback, now): (&playback::Playback, f64),
    ) -> AnimationFrame {
        let mut animation_parts = BTreeMap::new();
        let mut animation_bounds = BTreeMap::new();
        let mut needs_repaint = false;
        for (reference, (_, animation)) in &mut self.animations {
            if visible.contains(reference.as_str()) {
                let warning_count = animation.warnings().count();
                match animation.pose(
                    document.root(),
                    ui.ctx(),
                    playback.time(reference, now),
                    &mut self.next_animation_texture,
                ) {
                    Ok((parts, bounds)) => {
                        if animation.warnings().count() > warning_count {
                            *status = format!(
                                "{}: {}",
                                reference.as_str(),
                                animation.warnings().collect::<Vec<_>>().join("; ")
                            );
                        }
                        if !needs_repaint {
                            needs_repaint = playback.running(reference) && !animation.finished();
                        }
                        self.assets.remove(reference);
                        animation_parts.insert(reference.clone(), parts);
                        animation_bounds.insert(reference.clone(), bounds);
                    }
                    Err(error) => {
                        *status = format!("{}: {error}", reference.as_str());
                        if !self.assets.contains_key(reference) {
                            self.assets.insert(
                                reference.clone(),
                                placeholder::missing_visual(ui.ctx(), prepared, reference),
                            );
                        }
                    }
                }
            }
        }
        if needs_repaint {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }

        AnimationFrame {
            parts: animation_parts,
            bounds: animation_bounds,
        }
    }
    pub(in crate::scene_view) fn frame(
        &self,
        active_on: &BTreeSet<&str>,
        pressed: Option<&AssetRef>,
        animation: AnimationFrame,
    ) -> FrameResources<'_> {
        let labels = self
            .labels
            .iter()
            .map(|(reference, labels)| {
                (
                    reference.clone(),
                    labels
                        .iter()
                        .map(|label| label.as_ref().map(|(frame, _, _)| *frame))
                        .collect(),
                )
            })
            .collect();

        let mut assets = BTreeMap::new();
        let mut textures = BTreeMap::new();
        let mut pixels = BTreeMap::new();
        for (reference, ready) in &self.assets {
            let alternate = match reference.parts().0 {
                scene_logic::edit::Kind::Toggle => active_on.contains(reference.as_str()),
                scene_logic::edit::Kind::Button => pressed == Some(reference),
                _ => false,
            };
            let (image, texture) = if alternate {
                ready
                    .alternate
                    .as_ref()
                    .map(|(image, texture)| (image, texture))
                    .unwrap_or((&ready.image, &ready.texture))
            } else {
                (&ready.image, &ready.texture)
            };

            // Adjacent slices of a window often share the same texture and pixel buffer.
            let mut last_texture = None;
            for patch in &image.patches {
                if last_texture.replace(patch.texture) == Some(patch.texture) {
                    continue;
                }
                textures.insert(patch.texture, texture.id());
                pixels.insert(patch.texture, image.pixels.clone());
            }
            assets.insert(
                reference.clone(),
                FrameAsset {
                    local_bounds: if reference.parts().0 == Kind::Button {
                        ready.image.bounds
                    } else {
                        image.bounds
                    },
                    patches: &image.patches,
                    enabled: !ready.failed,
                },
            );
        }
        for (label, texture, buffer) in self.labels.values().flatten().flatten() {
            textures.insert(label.texture, texture.id());
            pixels.insert(label.texture, buffer.clone());
        }
        for (_, animation) in self.animations.values() {
            textures.extend(animation.textures());
            pixels.extend(
                animation
                    .gpu_pixels()
                    .map(|(id, pixels)| (id, pixels.clone())),
            );
        }
        for (reference, bounds) in animation.bounds {
            assets.insert(
                reference,
                FrameAsset {
                    local_bounds: bounds,
                    patches: &[],
                    enabled: true,
                },
            );
        }

        FrameResources {
            assets,
            labels,
            textures,
            pixels,
            animation_parts: animation.parts,
        }
    }
}
