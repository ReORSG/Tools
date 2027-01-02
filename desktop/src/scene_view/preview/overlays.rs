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
use scene_logic::document::{OverlayBounds, OverlayCommand, OverlayOptions};

pub(in crate::scene_view) enum OverlayAction {
    Open(String),
    Close,
}

impl From<OverlayCommand<'_>> for OverlayAction {
    fn from(command: OverlayCommand<'_>) -> Self {
        match command {
            OverlayCommand::Open(scene) => Self::Open(scene.as_str().into()),
            OverlayCommand::Close => Self::Close,
        }
    }
}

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
    pub back_requested: bool,
}

struct Layer {
    branch: String,
    parent: Option<usize>,
    opened: bool,
    options: OverlayOptions,
    outside_press: bool,
    document: Document,
    editor: SceneEditor,
    initial_on: BTreeSet<String>,
}

#[derive(Default)]
pub(in crate::scene_view) struct OverlayPreview {
    key: Option<(PathBuf, String, Vec<String>)>,
    layers: Vec<Layer>,
    choice: String,
    scene_browser: crate::widgets::scene_browser::SceneBrowser,
    scene_candidates: Option<BTreeMap<String, String>>,
    error: Option<String>,
}

impl OverlayPreview {
    pub fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.opened = false;
            layer.outside_press = false;
            layer.editor.audio.stop();
            layer.editor = SceneEditor {
                preview: true,
                ..Default::default()
            };
        }
    }

    pub fn apply(
        &mut self,
        source: Option<usize>,
        commands: Vec<OverlayAction>,
        ctx: &egui::Context,
    ) {
        for command in commands {
            match command {
                OverlayAction::Open(name) => {
                    if let Some(layer) = self
                        .layers
                        .iter_mut()
                        .find(|layer| layer.parent == source && layer.branch == name)
                        && !layer.opened
                    {
                        layer.opened = true;
                        layer.editor.preview_on.clone_from(&layer.initial_on);
                        layer.editor.preview_groups.clear();
                        layer.editor.scroll = Default::default();
                        layer.editor.playback.restart(ctx.input(|input| input.time));
                    }
                }
                OverlayAction::Close => {
                    if let Some(index) = source {
                        self.close(index);
                    }
                }
            }
        }
        ctx.request_repaint();
    }

    fn close(&mut self, index: usize) {
        for current in index..self.layers.len() {
            if current != index
                && self.layers[current]
                    .parent
                    .is_none_or(|parent| parent < index)
            {
                break;
            }
            let layer = &mut self.layers[current];
            layer.opened = false;
            layer.outside_press = false;
            layer.editor.pointer.cancel();
            layer.editor.scroll.cancel_drag();
            layer.editor.audio.stop();
            layer.editor = SceneEditor {
                preview: true,
                ..Default::default()
            };
        }
    }

    pub fn edit(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        scene: &SceneDocument,
        value: &mut std::borrow::Cow<'_, Value>,
        status: &mut String,
    ) -> bool {
        let mut names = scene.overlays.clone();
        let mut options = scene.overlay_options;
        let mut change = None;
        ui.collapsing("オーバーレイScene", |ui| {
            let mut configured = options.is_some();
            if ui.checkbox(&mut configured, "子Sceneの表示設定").changed() {
                options = configured.then(OverlayOptions::default);
            }
            if let Some(options) = &mut options {
                ui.checkbox(&mut options.dim_below, "下層を暗転");
                ui.checkbox(&mut options.close_on_outside_tap, "枠外タップで閉じる");
                let mut bounds_enabled =
                    options.window_bounds.is_some() || options.close_on_outside_tap;
                ui.add_enabled_ui(!options.close_on_outside_tap, |ui| {
                    ui.checkbox(&mut bounds_enabled, "ウィンドウ枠を設定");
                });
                if bounds_enabled {
                    let bounds = options.window_bounds.get_or_insert(OverlayBounds {
                        px: 0.,
                        py: 0.,
                        width: 640.,
                        height: 400.,
                    });
                    ui.horizontal(|ui| {
                        ui.label("X / Y");
                        crate::widgets::numeric_input::drag(ui, &mut bounds.px, |field| field);
                        crate::widgets::numeric_input::drag(ui, &mut bounds.py, |field| field);
                    });
                    ui.horizontal(|ui| {
                        ui.label("幅 / 高さ");
                        crate::widgets::numeric_input::drag(ui, &mut bounds.width, |field| field.range(1.0..=f64::MAX));
                        crate::widgets::numeric_input::drag(ui, &mut bounds.height, |field| field.range(1.0..=f64::MAX));
                    });
                } else {
                    options.window_bounds = None;
                }
            }
            egui::ScrollArea::vertical()
                .max_height(128.0)
                .id_salt("overlay-order")
                .show(ui, |ui| {
                    for (index, name) in scene.overlays.iter().enumerate() {
                        ui.horizontal(|ui| {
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
                    let name = &names[index];
                    let referenced = scene.layout().ok().is_some_and(|layout| {
                        layout.nodes.values().any(|node| {
                            scene_logic::document::button_overlay_commands(node.data)
                                .is_ok_and(|commands| commands.iter().any(|command| matches!(command, OverlayCommand::Open(target) if target.as_str() == name)))
                        })
                    });
                    if referenced {
                        *status = format!("{name}: 開くボタンのイベントを先に削除してください。");
                    } else {
                        names.remove(index);
                    }
                }
            }
            ui.horizontal(|ui| {
                let picker = egui::ComboBox::from_id_salt("overlay-scene-choice")
                    .width((ui.available_width() - 64.0).clamp(120.0, 400.0))
                    .truncate()
                    .height(480.0)
                    .close_behavior(egui::popup::PopupCloseBehavior::CloseOnClickOutside)
                    .selected_text(if self.choice.is_empty() {
                        "Sceneを選択"
                    } else {
                        &self.choice
                    })
                    .show_ui(ui, |ui| {
                        if self.scene_candidates.is_none() {
                            match tools_desktop::scene_catalog::catalogue(root, None) {
                                Ok(files) => self.scene_candidates = Some(files),
                                Err(error) => *status = error,
                            }
                        }
                        if let Some(files) = &self.scene_candidates
                            && let Some(name) = self.scene_browser.show(
                                ui,
                                files.keys().filter(|name| *name != &scene.scene && !names.contains(name)).map(String::as_str),
                                &self.choice,
                            )
                        {
                            self.choice = name;
                            ui.memory_mut(|memory| memory.close_popup());
                        }
                    });
                if picker.inner.is_none() {
                    self.scene_candidates = None;
                }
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
        if names == scene.overlays && options == scene.overlay_options {
            return false;
        }
        let value = value.to_mut();
        value["overlays"] = serde_json::json!(names);
        if let Some(options) = options {
            value["overlay_options"] = serde_json::json!(options);
        } else if let Some(fields) = value.as_object_mut() {
            fields.remove("overlay_options");
        }
        true
    }

    pub fn sync(&mut self, root: &Path, scene: &SceneDocument) -> Result<(), String> {
        let key = (root.to_owned(), scene.scene.clone(), scene.overlays.clone());
        if self.key.as_ref() == Some(&key) {
            return self.error.clone().map_or(Ok(()), Err);
        }
        self.key = Some(key);
        self.layers.clear();
        let result = self.load(root, scene);
        self.error = result.as_ref().err().cloned();
        result
    }

    fn load(&mut self, root: &Path, scene: &SceneDocument) -> Result<(), String> {
        let mut documents = VecDeque::new();
        let ordered = scene_logic::document::resolve_overlays(scene, |name| {
            let document = navigation::load(root, name)?;
            let parsed =
                tools_desktop::parse_resolved_scene(document.text.as_bytes(), Some(name.as_str()))?;
            documents.push_back(document);
            Ok(parsed)
        })
        .map_err(|error| error.to_string())?;
        let mut ordered = ordered.into_iter();
        let mut layers = Vec::new();
        let mut parents = vec![(None, scene.overlays.len())];
        while let Some((parent, remaining)) = parents.last_mut() {
            if *remaining == 0 {
                parents.pop();
                continue;
            }
            *remaining -= 1;
            let parent = *parent;
            let parsed = ordered.next().ok_or("Incomplete overlay resolution")?;
            let document = documents.pop_front().ok_or("Missing overlay document")?;
            parents.push((Some(layers.len()), parsed.overlays.len()));
            let editor = SceneEditor {
                preview: true,
                ..Default::default()
            };
            let (prepared, _) = parsed
                .prepare_editor(scene::LIMITS)
                .map_err(|error| format!("{}: {error:?}", parsed.scene))?;
            layers.push(Layer {
                branch: parsed.scene.clone(),
                parent,
                opened: false,
                options: parsed.overlay_options.unwrap_or_default(),
                outside_press: false,
                document,
                editor,
                initial_on: prepared.initial_on,
            });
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
        playback: &crate::scene_view::rendering::playback::Playback,
        root_assets: &BTreeMap<AssetRef, crate::scene_view::Ready>,
    ) -> Rendered {
        self.prepare_opened(ui.ctx(), root_assets, status);
        let paused = playback.paused();
        let interactive = playback.interactive();
        let top = self.layers.iter().rposition(|layer| layer.opened);
        let mut transition = None;
        let mut back_requested = false;
        let mut batches = Vec::new();
        let mut commands = Vec::new();
        let mut outside_close = None;
        // Evaluate input front to back; submit the resulting draw batches back to front.
        for (index, layer) in self.layers.iter_mut().enumerate().rev() {
            if !layer.opened {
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
            let is_top = top == Some(index);
            let outside = if is_top && interactive {
                outside_input(ui, response, layer)
            } else {
                layer.outside_press = false;
                (false, false)
            };
            if outside.1 {
                outside_close = Some(index);
            }
            let allowed = is_top && interactive && !outside.0;
            if !allowed {
                layer.editor.pointer.cancel();
                layer.editor.scroll.cancel_drag();
            }
            layer.editor.overlay_pass = Some(OverlayPass {
                response: response.clone(),
                allowed,
                claimed: false,
                batch: None,
            });
            layer
                .editor
                .show_scene(&mut child, &mut layer.document, status, false, true);
            let pass = layer.editor.overlay_pass.take().expect("overlay pass");
            if is_top {
                commands = std::mem::take(&mut layer.editor.pending_overlay_commands);
            }
            if let Some(next) = layer.editor.pending_scene.take() {
                transition = Some(next);
            }
            back_requested |= std::mem::take(&mut layer.editor.overlay_back_requested);
            if let Some(mut batch) = pass.batch {
                batch.dim_below = layer.options.dim_below;
                batches.push(batch);
            }
        }
        if let Some(index) = outside_close {
            self.close(index);
            ui.ctx().request_repaint();
        } else if top.is_some() && !commands.is_empty() {
            self.apply(top, commands, ui.ctx());
        }
        Rendered {
            batches: batches.into_iter().rev().collect(),
            claimed: top.is_some(),
            transition,
            back_requested,
        }
    }

    fn prepare_opened(
        &mut self,
        ctx: &egui::Context,
        root_assets: &BTreeMap<AssetRef, crate::scene_view::Ready>,
        status: &mut String,
    ) {
        if !self
            .layers
            .iter()
            .any(|layer| layer.opened && layer.editor.source.as_ref() != layer.document.text)
        {
            return;
        }
        let mut textures = SceneEditor::texture_pool(root_assets);
        for layer in &self.layers {
            if layer.opened {
                textures.extend(SceneEditor::texture_pool(&layer.editor.visuals.assets));
            }
        }
        for layer in &mut self.layers {
            if !layer.opened || layer.editor.source.as_ref() == layer.document.text {
                continue;
            }
            let result = (|| -> Result<(), String> {
                let parsed = tools_desktop::parse_resolved_scene(
                    layer.document.text.as_bytes(),
                    Some(&layer.branch),
                )?;
                let (prepared, _) = parsed
                    .prepare_editor(scene::LIMITS)
                    .map_err(|error| format!("{error:?}"))?;
                layer
                    .editor
                    .reload(ctx, &layer.document, &parsed, textures.clone());
                layer.editor.reload_labels(ctx, &layer.document, &prepared);
                textures.extend(SceneEditor::texture_pool(&layer.editor.visuals.assets));
                Ok(())
            })();
            if let Err(error) = result {
                *status = format!("{}: {error}", layer.branch);
                layer.opened = false;
            }
        }
    }
}

fn outside_input(ui: &egui::Ui, response: &egui::Response, layer: &mut Layer) -> (bool, bool) {
    let size = [
        f64::from(response.rect.width()),
        f64::from(response.rect.height()),
    ];
    let Some(view) = scene_logic::geometry::Viewport::show_all(size, [0.0; 4]) else {
        layer.outside_press = false;
        return (true, false);
    };
    ui.input(|input| {
        let point = input
            .pointer
            .interact_pos()
            .filter(|point| response.rect.contains(*point));
        let outside = point.is_some_and(|point| {
            let local = point - response.rect.min;
            // Logical x/y = offset from canvas center / scale, with y increasing upward.
            let logical = [
                (f64::from(local.x) - view.center[0]) / view.scale,
                (view.center[1] - f64::from(local.y)) / view.scale,
            ];
            layer
                .options
                .window_bounds
                .is_some_and(|bounds| !bounds.contains(logical))
        });
        if input.pointer.primary_pressed() {
            layer.outside_press = outside && layer.options.close_on_outside_tap;
        }
        if response.dragged()
            || input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::PointerGone))
        {
            layer.outside_press = false;
        }
        let close = input.pointer.button_clicked(egui::PointerButton::Primary)
            && layer.outside_press
            && outside;
        if input.pointer.primary_released() || !input.pointer.primary_down() {
            layer.outside_press = false;
        }
        (outside || layer.outside_press, close)
    })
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
