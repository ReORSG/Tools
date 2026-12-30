use super::placeholder::placeholder;
use crate::scene_view::{
    AssetRef, BTreeMap, Document, FrameLabel, Ready, SceneDocument, SceneEditor, egui,
    rendering::{navigation, visuals},
    scene,
};
pub(in crate::scene_view) type TexturePool = BTreeMap<usize, (scene::Pixels, egui::TextureHandle)>;

impl SceneEditor {
    pub(in crate::scene_view) fn texture_pool(assets: &BTreeMap<AssetRef, Ready>) -> TexturePool {
        let mut textures = BTreeMap::new();
        for ready in assets.values() {
            textures.insert(
                std::sync::Arc::as_ptr(&ready.image.pixels.rgba) as usize,
                (ready.image.pixels.clone(), ready.texture.clone()),
            );
            if let Some((image, texture)) = &ready.alternate {
                textures.insert(
                    std::sync::Arc::as_ptr(&image.pixels.rgba) as usize,
                    (image.pixels.clone(), texture.clone()),
                );
            }
        }
        textures
    }
    pub(in crate::scene_view) fn reload(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        scene: &SceneDocument,
        mut textures: TexturePool,
    ) {
        if self.file != doc.file || self.root != doc.root() {
            self.visuals.assets.clear();
            self.gpu_texture = Default::default();
            self.preview_gpu_texture = Default::default();
            self.visuals.labels.clear();
            self.visuals.label_keys.clear();
            self.editing.layers.selected = None;
            self.editing.layers.drag_origins.clear();
            self.gestures.drag_start = None;
            self.gestures.camera = Default::default();
            self.gestures.handles = Default::default();
            self.gestures.marquee_start = None;
            self.scroll = Default::default();
            self.visuals.animations.clear();
            self.visuals.next_animation_texture = scene_logic::text::MAX_SCENE_LABELS as u32 + 1000;
            self.playback.restart(ctx.input(|input| input.time));
        }
        self.error.clear();
        // Resource refresh and draft parsing may occur on different frames.
        self.source = self
            .parsed_draft
            .as_ref()
            .filter(|draft| draft.source.as_ref() == doc.text)
            .map_or_else(|| doc.text.as_str().into(), |draft| draft.source.clone());
        self.file.clone_from(&doc.file);
        self.root = doc.root().into();
        let Ok(layout) = scene.layout() else {
            return;
        };
        self.visuals
            .assets
            .retain(|reference, _| layout.nodes.contains_key(reference));
        self.visuals
            .animations
            .retain(|reference, _| layout.nodes.contains_key(reference));
        textures.extend(Self::texture_pool(&self.visuals.assets));
        for (index, (reference, node)) in layout.nodes.iter().enumerate() {
            let mut key = node.data.clone();
            let mut primary = node.data.clone();
            if reference.parts().0 == scene_logic::edit::Kind::Cycle
                && let Some(name) = self.preview_cycles.get(reference.as_str())
                && let Some(states) = primary["states"].as_array_mut()
                && let Some(index) = states.iter().position(|state| state["name"] == *name)
            {
                states.swap(0, index);
                key["states"] = primary["states"].clone();
            }
            if let Some(fields) = key.as_object_mut() {
                for field in ["px", "py", "rotate", "flip_x", "flip_y"] {
                    fields.shift_remove(field);
                }
                if reference.parts().0 != scene_logic::edit::Kind::Window
                    && !scene_logic::document::Shape::uses_placement_scale(node.data)
                {
                    fields.shift_remove("sx");
                    fields.shift_remove("sy");
                }
            }
            if reference.parts().0 == scene_logic::edit::Kind::Animation {
                if !self
                    .visuals
                    .animations
                    .get(reference)
                    .is_some_and(|(previous, _)| *previous == key)
                {
                    self.visuals.animations.remove(reference);
                    match crate::animation_view::Animation::load(doc.root(), node.data) {
                        Ok(animation) => {
                            self.visuals.assets.remove(reference);
                            self.visuals
                                .animations
                                .insert(reference.clone(), (key, animation));
                        }
                        Err(error) => {
                            self.error
                                .push_str(&format!("{}: {error}\n", reference.as_str()));
                            self.visuals.assets.insert(
                                reference.clone(),
                                placeholder(ctx, reference, node.data, index as u32, key),
                            );
                        }
                    }
                }
                continue;
            }
            if let Some(ready) = self.visuals.assets.get_mut(reference)
                && ready.key == key
                && !ready.failed
            {
                for patch in &mut ready.image.patches {
                    patch.texture = index as u32;
                }
                if let Some((alternate, _)) = &mut ready.alternate {
                    for patch in &mut alternate.patches {
                        patch.texture = index as u32;
                    }
                }
                continue;
            }
            self.visuals.assets.remove(reference);
            if reference.parts().0 == scene_logic::edit::Kind::Toggle {
                primary["default"] = serde_json::json!("off");
            }
            match scene::resolve_visual(doc.root(), reference.parts().0, &primary, index as u32) {
                Ok(Some(image)) => {
                    let texture = shared_texture(ctx, &mut textures, &image.pixels);

                    let alternate = match scene::alternate_visual(
                        doc.root(),
                        reference.parts().0,
                        node.data,
                        index as u32,
                    ) {
                        Ok(Some(image)) => {
                            let texture = shared_texture(ctx, &mut textures, &image.pixels);

                            Some((image, texture))
                        }
                        Ok(None) => None,
                        Err(error) => {
                            self.error
                                .push_str(&format!("{}: {error}\n", reference.as_str()));
                            self.visuals.assets.insert(
                                reference.clone(),
                                placeholder(ctx, reference, node.data, index as u32, key),
                            );
                            continue;
                        }
                    };
                    self.visuals.assets.insert(
                        reference.clone(),
                        Ready {
                            image,
                            texture,
                            key,
                            alternate,
                            failed: false,
                        },
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    self.error
                        .push_str(&format!("{}: {error}\n", reference.as_str()));
                    if !matches!(
                        reference.parts().0,
                        scene_logic::edit::Kind::Bgm | scene_logic::edit::Kind::Se
                    ) {
                        self.visuals.assets.insert(
                            reference.clone(),
                            placeholder(ctx, reference, node.data, index as u32, key),
                        );
                    }
                }
            }
        }
    }

    pub(in crate::scene_view) fn reload_labels(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        prepared: &scene_logic::document::PreparedDocument<'_>,
    ) {
        let mut previous = std::mem::take(&mut self.visuals.labels);
        let mut keys = std::mem::take(&mut self.visuals.label_keys);
        let mut id = prepared.layout.nodes.len() as u32;
        let mut budget = scene_logic::text::RasterBudget::default();
        for (reference, labels) in &prepared.labels {
            let key = prepared.layout.nodes[reference].data["texts"].clone();
            if keys.remove(reference).as_ref() == Some(&key)
                && let Some(mut cached) = previous.remove(reference)
                && cached.iter().all(Option::is_some)
            {
                let mut next_budget =
                    scene_logic::text::RasterBudget::from_reserved_pixels(budget.reserved_pixels())
                        .unwrap();
                if cached
                    .iter()
                    .flatten()
                    .all(|(frame, _, _)| next_budget.reserve(frame.raster).is_ok())
                {
                    for (frame, _, _) in cached.iter_mut().flatten() {
                        frame.texture = id;
                        id += 1;
                    }
                    budget = next_budget;
                    self.visuals.labels.insert(reference.clone(), cached);
                    self.visuals.label_keys.insert(reference.clone(), key);
                    continue;
                }
            }
            self.visuals.label_keys.insert(reference.clone(), key);
            let mut ready = Vec::new();
            for label in labels {
                let result =
                    scene::raster_label(doc.root(), *label).and_then(|(raster, pixels)| {
                        budget.reserve(raster).map_err(|e| format!("{e:?}"))?;
                        Ok((raster, pixels))
                    });
                match result {
                    Ok((raster, pixels)) => {
                        let texture = ctx.load_texture(
                            reference.as_str(),
                            egui::ColorImage::from_rgba_unmultiplied(
                                pixels.size.map(|n| n as usize),
                                &pixels.rgba,
                            ),
                            egui::TextureOptions::LINEAR,
                        );
                        ready.push(Some((
                            FrameLabel {
                                raster,
                                texture: id,
                            },
                            texture,
                            pixels,
                        )));
                        id += 1;
                    }
                    Err(error) => {
                        ready.push(None);
                        self.error
                            .push_str(&format!("{}: {error}\n", reference.as_str()));
                    }
                }
            }
            self.visuals.labels.insert(reference.clone(), ready);
        }
    }
}

fn shared_texture(
    ctx: &egui::Context,
    textures: &mut TexturePool,
    pixels: &scene::Pixels,
) -> egui::TextureHandle {
    let key = std::sync::Arc::as_ptr(&pixels.rgba) as usize;
    textures
        .entry(key)
        .or_insert_with(|| {
            (
                pixels.clone(),
                ctx.load_texture(
                    "scene-image",
                    egui::ColorImage::from_rgba_unmultiplied(
                        pixels.size.map(|n| n as usize),
                        &pixels.rgba,
                    ),
                    egui::TextureOptions::LINEAR,
                ),
            )
        })
        .1
        .clone()
}

pub(in crate::scene_view) struct LoadedScene {
    name: String,
    document: Document,
    visuals: visuals::Visuals,
    error: String,
}

impl SceneEditor {
    pub(in crate::scene_view) fn request_scene(
        ctx: &egui::Context,
        root: &std::path::Path,
        name: scene_logic::transition::SceneName<'_>,
        textures: TexturePool,
    ) -> std::sync::mpsc::Receiver<Result<LoadedScene, String>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let root = root.to_owned();
        let name = name.as_str().to_owned();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let name =
                    scene_logic::transition::SceneName::new(&name).ok_or("Invalid scene name")?;
                let document = navigation::load(&root, name)?;
                let scene = tools_desktop::parse_resolved_scene(
                    document.text.as_bytes(),
                    Some(name.as_str()),
                )?;
                let (prepared, _) = scene
                    .prepare_editor(scene::LIMITS)
                    .map_err(|e| format!("{e:?}"))?;
                let mut loader = SceneEditor::default();
                loader.reload(&ctx, &document, &scene, textures);
                loader.reload_labels(&ctx, &document, &prepared);
                for (reference, (_, animation)) in &mut loader.visuals.animations {
                    if prepared.initial_visible.contains(reference.as_str()) {
                        if let Err(error) = animation.pose(
                            document.root(),
                            &ctx,
                            0.0,
                            &mut loader.visuals.next_animation_texture,
                        ) {
                            loader
                                .error
                                .push_str(&format!("{}: {error}\n", reference.as_str()));
                        }
                        for warning in animation.warnings() {
                            loader
                                .error
                                .push_str(&format!("{}: {warning}\n", reference.as_str()));
                        }
                    }
                }
                Ok(LoadedScene {
                    name: name.as_str().to_owned(),
                    document,
                    visuals: loader.visuals,
                    error: loader.error,
                })
            })();
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        receiver
    }

    pub(in crate::scene_view) fn install_scene(
        &mut self,
        loaded: LoadedScene,
        ctx: &egui::Context,
    ) {
        if let Some(name) = scene_logic::transition::SceneName::new(&loaded.name) {
            if std::mem::take(&mut self.pending_back) {
                self.scene_history.commit_back(name);
            } else {
                self.scene_history.enter(name);
            }
        }
        self.editing.layers.selected = None;
        self.editing.layers.selected_roots.clear();
        self.editing.group_panel = Default::default();
        self.gestures.camera = Default::default();
        self.gestures.handles = Default::default();
        self.editing.layers.drag_origins.clear();
        self.gestures.drag_start = None;
        self.gestures.marquee_start = None;
        self.source = loaded.document.text.as_str().into();
        self.file.clone_from(&loaded.document.file);
        self.root = loaded.document.root().into();
        self.gpu_texture = Default::default();
        self.preview_gpu_texture = Default::default();
        self.visuals = loaded.visuals;
        self.error = loaded.error;
        self.playback.restart(ctx.input(|input| input.time));
        self.destination = Some(loaded.document);
        self.entering_preview_scene = true;
    }
}
