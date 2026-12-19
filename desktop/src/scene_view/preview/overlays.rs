use crate::scene_view::{
    AssetRef, BTreeMap, Document, FrameState, Kind, SceneDocument, SceneEditor, Surface, Value,
    canvas::gestures,
    egui,
    rendering::{navigation, resources},
    scene,
};
use std::{
    collections::{BTreeSet, VecDeque},
    path::{Path, PathBuf},
};

type PendingScene = std::sync::mpsc::Receiver<Result<resources::LoadedScene, String>>;

mod composite;
pub(in crate::scene_view) use composite::{DrawBatch, draw_batches};

pub(in crate::scene_view) struct OverlayPass {
    pub response: egui::Response,
    pub allowed: bool,
    pub claimed: bool,
    pub batch: Option<DrawBatch>,
}

pub(in crate::scene_view) struct Rendered {
    pub batches: Vec<DrawBatch>,
    pub claimed: bool,
    pub transition: Option<PendingScene>,
}

struct Layer {
    branch: String,
    document: Document,
    editor: SceneEditor,
    initial_on: BTreeSet<String>,
}

#[derive(Default)]
pub(in crate::scene_view) struct OverlayPreview {
    key: Option<(PathBuf, String, Vec<String>)>,
    layers: Vec<Layer>,
    hidden: BTreeSet<String>,
    choice: String,
    error: Option<String>,
}

impl OverlayPreview {
    pub fn reset(&mut self, ctx: &egui::Context) {
        for layer in &mut self.layers {
            layer.editor.preview_on.clone_from(&layer.initial_on);
            layer.editor.preview_groups.clear();
            layer.editor.scroll = Default::default();
            layer.editor.pointer.cancel();
            layer.editor.audio.stop();
            layer.editor.playback.restart(ctx.input(|input| input.time));
        }
    }

    pub fn edit(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        scene: &SceneDocument,
        value: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut names = scene.overlays.clone();
        let mut change = None;
        ui.collapsing("オーバーレイScene", |ui| {
            egui::ScrollArea::vertical()
                .max_height(128.0)
                .id_salt("overlay-order")
                .show(ui, |ui| {
                    for (index, name) in scene.overlays.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let mut shown = !self.hidden.contains(name);
                            if ui.checkbox(&mut shown, "表示").changed() {
                                if shown {
                                    self.hidden.remove(name);
                                } else {
                                    self.hidden.insert(name.clone());
                                }
                            }
                            ui.label(name);
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                change = Some((index, Some(index - 1)));
                            }
                            if ui
                                .add_enabled(index + 1 < names.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                change = Some((index, Some(index + 1)));
                            }
                            if ui.button("削除").clicked() {
                                change = Some((index, None));
                            }
                        });
                    }
                });
            if let Some((index, destination)) = change {
                if let Some(destination) = destination {
                    names.swap(index, destination);
                } else {
                    self.hidden.remove(&names.remove(index));
                }
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("overlay-scene-choice")
                    .selected_text(if self.choice.is_empty() {
                        "Sceneを選択"
                    } else {
                        &self.choice
                    })
                    .show_ui(ui, |ui| {
                        match tools_desktop::scene_catalog::catalogue(root, None) {
                            Ok(files) => {
                                for name in files.keys() {
                                    if name != &scene.scene && !names.contains(name) {
                                        ui.selectable_value(
                                            &mut self.choice,
                                            name.to_owned(),
                                            name,
                                        );
                                    }
                                }
                            }
                            Err(error) => *status = error,
                        }
                    });
                if ui
                    .add_enabled(!self.choice.is_empty(), egui::Button::new("追加"))
                    .clicked()
                {
                    let name = self.choice.trim();
                    if name == scene.scene
                        || names.iter().any(|item| item == name)
                        || scene_logic::transition::SceneName::new(name).is_none()
                    {
                        *status = format!("Invalid or duplicate overlay Scene: {name}");
                    } else {
                        match tools_desktop::scene_catalog::resolve(root, name).and_then(|file| {
                            Document::open(root, tools_desktop::Editor::Scene, &file)
                        }) {
                            Ok(_) => {
                                names.push(name.into());
                                self.choice.clear();
                            }
                            Err(error) => *status = error,
                        }
                    }
                }
            });
        });
        if names == scene.overlays {
            return false;
        }
        value["overlays"] = serde_json::json!(names);
        true
    }

    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        scene: &SceneDocument,
    ) -> Result<(), String> {
        let key = (root.to_owned(), scene.scene.clone(), scene.overlays.clone());
        if self.key.as_ref() == Some(&key) {
            return self.error.clone().map_or(Ok(()), Err);
        }
        if self
            .key
            .as_ref()
            .is_some_and(|previous| previous.0 != key.0 || previous.1 != key.1)
        {
            self.hidden.clear();
        }
        self.key = Some(key);
        self.layers.clear();
        self.hidden.retain(|name| scene.overlays.contains(name));
        let result = self.load(ctx, root, scene);
        self.error = result.as_ref().err().cloned();
        result
    }

    fn load(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        scene: &SceneDocument,
    ) -> Result<(), String> {
        let mut documents = VecDeque::new();
        let ordered = scene_logic::document::resolve_overlays(scene, |name| {
            let document = navigation::load(root, name)?;
            let parsed = tools_desktop::parse_scene(document.text.as_bytes(), Some(name.as_str()))?;
            documents.push_back(document);
            Ok(parsed)
        })
        .map_err(|error| error.to_string())?;
        let mut ordered = ordered.into_iter();
        let mut layers = Vec::new();
        let mut textures = resources::TexturePool::new();
        for branch in &scene.overlays {
            let mut pending = 1;
            while pending > 0 {
                let parsed = ordered.next().ok_or("Incomplete overlay resolution")?;
                let document = documents.pop_front().ok_or("Missing overlay document")?;
                pending = pending - 1 + parsed.overlays.len();
                let mut editor = SceneEditor {
                    preview: true,
                    ..Default::default()
                };
                editor.reload(ctx, &document, &parsed, textures.clone());
                textures.extend(SceneEditor::texture_pool(&editor.visuals.assets));
                let (prepared, _) = parsed
                    .prepare_editor(scene::LIMITS)
                    .map_err(|error| format!("{}: {error:?}", parsed.scene))?;
                editor.reload_labels(ctx, &document, &prepared);
                editor.preview_on = prepared.initial_on.clone();
                layers.push(Layer {
                    branch: branch.clone(),
                    document,
                    editor,
                    initial_on: prepared.initial_on,
                });
            }
        }
        self.layers = layers;
        Ok(())
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        status: &mut String,
        condition: &str,
        paused: bool,
        interactive: bool,
    ) -> Rendered {
        let mut claimed = false;
        let mut transition = None;
        let mut batches = Vec::new();
        // Evaluate input front to back; submit the resulting draw batches back to front.
        for (index, layer) in self.layers.iter_mut().enumerate().rev() {
            if self.hidden.contains(&layer.branch) {
                layer.editor.pointer.cancel();
                layer.editor.scroll.cancel_drag();
                layer.editor.audio.stop();
                continue;
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("overlay", index))
                    .max_rect(response.rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(response.rect.intersect(ui.clip_rect()));
            layer.editor.preview_condition = condition.to_owned();
            layer
                .editor
                .playback
                .set_paused(ui.input(|input| input.time), paused);
            layer.editor.playback.set_interactive(interactive);
            if !interactive {
                layer.editor.pointer.cancel();
            }
            layer.editor.overlay_pass = Some(OverlayPass {
                response: response.clone(),
                allowed: !claimed,
                claimed: false,
                batch: None,
            });
            layer
                .editor
                .show_scene(&mut child, &mut layer.document, status, false, true);
            let pass = layer.editor.overlay_pass.take().expect("overlay pass");
            claimed |= pass.claimed;
            if let Some(next) = layer.editor.pending_scene.take() {
                transition = Some(next);
            }
            if let Some(batch) = pass.batch {
                batches.push(batch);
            }
        }
        Rendered {
            batches: batches.into_iter().rev().collect(),
            claimed,
            transition,
        }
    }
}

#[cfg(test)]
mod tests;

impl OverlayPass {
    pub(in crate::scene_view) fn hit(
        ui: &egui::Ui,
        scene: &SceneDocument,
        canvas: gestures::Canvas<'_>,
        positions: &BTreeMap<String, scene_logic::scroll::ScrollPosition>,
        pressed: Option<&AssetRef>,
        visible_groups: &BTreeMap<&str, bool>,
        interactive: bool,
    ) -> bool {
        let gestures::Canvas {
            response,
            prepared,
            assets,
            visible,
            view,
            ..
        } = canvas;
        let position = ui
            .input(|input| input.pointer.interact_pos())
            .filter(|point| response.rect.contains(*point));

        let positions = positions
            .iter()
            .map(|(name, position)| (name.as_str(), *position))
            .collect();
        let frame = prepared.frame(
            assets,
            &FrameState {
                visible,
                scroll_positions: &positions,
                pressed,
            },
        );
        position.is_some_and(|point| {
            let local = point - response.rect.min;
            let point = [f64::from(local.x), f64::from(local.y)];
            (interactive
                && (!frame.hits(view, point).is_empty()
                    || frame
                        .frontmost_visual_path(view, &[point])
                        .is_some_and(|reference| reference.parts().0 == Kind::Animation)
                    || scene
                        .assets
                        .background
                        .get("main")
                        .is_some_and(|record| record.get("button").is_some())
                        && view
                            .surface_clip(None)
                            .is_some_and(|rect| rect.contains(point))))
                || scene_logic::scroll::last_scroll_target(
                    view,
                    point,
                    prepared
                        .scroll_groups
                        .iter()
                        .filter(|(name, _)| visible_groups.get(*name) == Some(&true))
                        .map(|(name, group)| (*name, group.viewport)),
                )
                .is_some()
        })
    }
}
