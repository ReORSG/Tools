use super::*;
impl SceneEditor {
    pub(super) fn reload(&mut self, ui: &egui::Ui, doc: &Document, scene: &SceneDocument) {
        if self.file != doc.file || self.root != doc.root() {
            self.assets.clear();
            self.labels.clear();
            self.selected = None;
            self.drag_origins.clear();
            self.drag_start = None;
            self.camera = Default::default();
            self.handles = Default::default();
            self.marquee_start = None;
            self.scroll = Default::default();
            self.animations.clear();
            self.next_animation_texture = scene_logic::text::MAX_SCENE_LABELS as u32 + 1000;
            self.animation_started = ui.input(|input| input.time);
        }
        self.error.clear();
        self.source.clone_from(&doc.text);
        self.file.clone_from(&doc.file);
        self.root = doc.root().into();
        let Ok(layout) = scene.layout() else {
            return;
        };
        self.assets
            .retain(|reference, _| layout.nodes.contains_key(reference));
        self.animations
            .retain(|reference, _| layout.nodes.contains_key(reference));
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
                    .animations
                    .get(reference)
                    .is_some_and(|(previous, _)| *previous == key)
                {
                    self.animations.remove(reference);
                    match crate::animation_view::Animation::load(doc.root(), node.data) {
                        Ok(animation) => {
                            self.animations.insert(reference.clone(), (key, animation));
                        }
                        Err(error) => self
                            .error
                            .push_str(&format!("{}: {error}\n", reference.as_str())),
                    }
                }
                continue;
            }
            if let Some(ready) = self.assets.get_mut(reference)
                && ready.key == key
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
            self.assets.remove(reference);
            let mut primary = node.data.clone();
            if reference.parts().0 == scene_logic::edit::Kind::Toggle {
                primary["default"] = serde_json::json!("off");
            }
            match scene::resolve_visual(doc.root(), reference.parts().0, &primary, index as u32) {
                Ok(Some(image)) => {
                    let size = image.pixels.size.map(|n| n as usize);
                    let texture = ui.ctx().load_texture(
                        reference.as_str(),
                        egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels.rgba),
                        egui::TextureOptions::LINEAR,
                    );

                    let alternate = match scene::alternate_visual(
                        doc.root(),
                        reference.parts().0,
                        node.data,
                        index as u32,
                    ) {
                        Ok(Some(image)) => {
                            let texture = ui.ctx().load_texture(
                                reference.as_str(),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    image.pixels.size.map(|n| n as usize),
                                    &image.pixels.rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            );

                            Some((image, texture))
                        }
                        Ok(None) => None,
                        Err(error) => {
                            self.error
                                .push_str(&format!("{}: {error}\n", reference.as_str()));
                            None
                        }
                    };
                    self.assets.insert(
                        reference.clone(),
                        Ready {
                            image,
                            texture,
                            key,
                            alternate,
                        },
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    self.error
                        .push_str(&format!("{}: {error}\n", reference.as_str()));
                }
            }
        }
    }

    pub(super) fn reload_labels(
        &mut self,
        ui: &egui::Ui,
        doc: &Document,
        prepared: &scene_logic::document::PreparedDocument<'_>,
    ) {
        self.labels.clear();
        let mut id = prepared.layout.nodes.len() as u32;
        let mut budget = scene_logic::text::RasterBudget::default();
        for (reference, labels) in &prepared.labels {
            let mut ready = Vec::new();
            for label in labels {
                let result =
                    scene::raster_label(doc.root(), *label).and_then(|(raster, pixels)| {
                        budget.reserve(raster).map_err(|e| format!("{e:?}"))?;
                        Ok((raster, pixels))
                    });
                match result {
                    Ok((raster, pixels)) => {
                        let texture = ui.ctx().load_texture(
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
            self.labels.insert(reference.clone(), ready);
        }
    }
}
