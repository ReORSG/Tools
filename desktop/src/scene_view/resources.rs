use super::*;
pub(super) type TexturePool = BTreeMap<usize, (scene::Pixels, egui::TextureHandle)>;

pub(super) fn placeholder(
    ctx: &egui::Context,
    reference: &AssetRef,
    value: &Value,
    id: u32,
    key: Value,
) -> Ready {
    use scene_logic::{drawing::DrawPatch, edit::Kind, uv::UvRect};
    const SIDE: u32 = 64;
    let kind = reference.parts().0;
    let size = match kind {
        Kind::Background => [
            scene_logic::geometry::SCENE_WIDTH,
            scene_logic::geometry::SCENE_HEIGHT,
        ],
        Kind::Window => std::array::from_fn(|axis| {
            let extent = value["size"][["width", "height"][axis]]
                .as_f64()
                .unwrap_or(f64::from(SIDE));
            let scale = value[["sx", "sy"][axis]].as_f64().unwrap_or(1.0).abs();
            // Window scaling is applied to local geometry instead of the placement matrix.
            let result = extent * scale;
            if result.is_finite() && result > 0.0 {
                result
            } else {
                f64::from(SIDE)
            }
        }),
        _ => [f64::from(SIDE); 2],
    };
    let mut rgba = vec![0; (SIDE * SIDE * 4) as usize];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let edge = (!(2..SIDE - 2).contains(&x) && y % 12 < 7)
                || (!(2..SIDE - 2).contains(&y) && x % 12 < 7);
            if edge {
                let index = ((y * SIDE + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[255, 184, 64, 255]);
            }
        }
    }
    let pixels = scene::Pixels::new([SIDE; 2], rgba);
    let texture = ctx.load_texture(
        reference.as_str(),
        egui::ColorImage::from_rgba_unmultiplied([SIDE as usize; 2], &pixels.rgba),
        egui::TextureOptions::NEAREST,
    );
    let bounds = scene::centered(size);
    Ready {
        image: AssetImage {
            pixels,
            bounds,
            patches: vec![DrawPatch {
                texture: id,
                local: bounds,
                uv: UvRect::FULL,
                flip_x: false,
                repeat: None,
            }],
        },
        key,
        texture,
        alternate: None,
        failed: true,
    }
}
impl SceneEditor {
    pub(super) fn texture_pool(assets: &BTreeMap<AssetRef, Ready>) -> TexturePool {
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
    pub(super) fn reload(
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
        self.source.clone_from(&doc.text);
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
            if let Some(fields) = key.as_object_mut() {
                for field in ["px", "py", "rotate", "flip_x", "flip_y"] {
                    fields.shift_remove(field);
                }
                if reference.parts().0 != scene_logic::edit::Kind::Window {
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
            let mut primary = node.data.clone();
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

    pub(super) fn reload_labels(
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

pub(super) struct LoadedScene {
    document: Document,
    visuals: visuals::Visuals,
    error: String,
}

impl SceneEditor {
    pub(super) fn request_scene(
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
                let scene =
                    tools_desktop::parse_scene(document.text.as_bytes(), Some(name.as_str()))?;
                let (prepared, _) = scene
                    .prepare_editor(scene::LIMITS)
                    .map_err(|e| format!("{e:?}"))?;
                let mut loader = SceneEditor::default();
                loader.reload(&ctx, &document, &scene, textures);
                loader.reload_labels(&ctx, &document, &prepared);
                for (reference, (_, animation)) in &mut loader.visuals.animations {
                    if prepared.initial_visible.contains(reference.as_str())
                        && let Err(error) = animation.pose(
                            document.root(),
                            &ctx,
                            0.0,
                            &mut loader.visuals.next_animation_texture,
                        )
                    {
                        loader
                            .error
                            .push_str(&format!("{}: {error}\n", reference.as_str()));
                    }
                }
                Ok(LoadedScene {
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

    pub(super) fn install_scene(&mut self, loaded: LoadedScene, ctx: &egui::Context) {
        self.editing.layers.selected = None;
        self.editing.layers.selected_roots.clear();
        self.editing.group_panel = Default::default();
        self.gestures.camera = Default::default();
        self.gestures.handles = Default::default();
        self.editing.layers.drag_origins.clear();
        self.gestures.drag_start = None;
        self.gestures.marquee_start = None;
        self.source.clone_from(&loaded.document.text);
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

pub(super) fn missing_visual(
    ctx: &egui::Context,
    prepared: &scene_logic::document::PreparedDocument<'_>,
    reference: &AssetRef,
) -> Ready {
    let node = &prepared.layout.nodes[reference];
    let id = prepared
        .layout
        .nodes
        .keys()
        .position(|key| key == reference)
        .unwrap_or_default() as u32;
    placeholder(ctx, reference, node.data, id, node.data.clone())
}
