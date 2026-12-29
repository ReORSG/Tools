use super::*;
use scene_logic::document::PreparedDocument;

use scene_logic::document::{DocumentLoadError, DocumentPrepareError};

pub(super) struct ParsedDraft {
    pub(super) source: std::sync::Arc<str>,
    pub(super) value: Value,
    pub(super) scene: SceneDocument,
}

impl SceneEditor {
    pub(super) fn open_draft(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        status: &mut String,
    ) -> Option<std::sync::Arc<ParsedDraft>> {
        if self.entering_preview_scene {
            self.audio.begin_scene();
        }
        if self.root != document.root() || self.file != document.file {
            if !self.entering_preview_scene {
                self.audio.stop();
            }
            self.editing.group_panel = Default::default();
        }
        // A preview can render the same draft twice in one frame. Key the parse
        // independently of the resource cache because toolbar edits can return early.
        if let Some(parsed) = &self.parsed_draft
            && parsed.source.as_ref() == document.text
        {
            return Some(parsed.clone());
        }
        self.parsed_draft = None;
        let parsed =
            tools_core::json::parse(document.text.as_bytes(), tools_platform::read::MAX_READ)
                .and_then(|value| {
                    SceneDocument::from_resolved_value(value.clone(), None)
                        .map(|scene| (value, scene))
                });
        match parsed {
            Ok((value, scene)) => {
                let parsed = std::sync::Arc::new(ParsedDraft {
                    source: if self.source.as_ref() == document.text {
                        self.source.clone()
                    } else {
                        document.text.as_str().into()
                    },
                    value,
                    scene,
                });
                self.parsed_draft = Some(parsed.clone());
                Some(parsed)
            }
            Err(error) => {
                self.audio.stop();
                ui.colored_label(egui::Color32::LIGHT_RED, &error);
                *status = error;
                None
            }
        }
    }
    fn diagnostics(
        &mut self,
        ui: &mut egui::Ui,
        prepared: &PreparedDocument<'_>,
        diagnostics: &[DocumentPrepareError],
        reload: bool,
    ) {
        if reload {
            for diagnostic in diagnostics {
                let reference = match diagnostic {
                    DocumentPrepareError::Placement(reference, _)
                    | DocumentPrepareError::Window(reference, _)
                    | DocumentPrepareError::Animation(reference)
                    | DocumentPrepareError::Dependency(DocumentLoadError::Asset(reference, _)) => {
                        reference
                    }
                    _ => continue,
                };
                if matches!(
                    reference.parts().0,
                    scene_logic::edit::Kind::Bgm | scene_logic::edit::Kind::Se
                ) || self
                    .visuals
                    .assets
                    .get(reference)
                    .is_some_and(|ready| ready.failed)
                {
                    continue;
                }
                self.visuals.animations.remove(reference);
                self.visuals.assets.insert(
                    reference.clone(),
                    placeholder::missing_visual(ui.ctx(), prepared, reference),
                );
            }
        }
        if !diagnostics.is_empty() || !self.error.is_empty() {
            ui.collapsing(
                "素材・Sceneの警告（編集を継続できます）",
                |ui| {
                    for diagnostic in diagnostics {
                        ui.colored_label(egui::Color32::YELLOW, format!("{diagnostic:?}"));
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(egui::Color32::YELLOW, &self.error);
                    }
                },
            );
        }
    }
    fn reset_cycle_choices(&mut self) -> bool {
        let changed = !self.preview_cycles.is_empty();
        self.preview_cycles.clear();
        changed
    }

    pub(super) fn prepare_view<'a>(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        status: &mut String,
        scene: &'a SceneDocument,
        update: toolbar::ToolbarUpdate,
    ) -> Option<PreparedDocument<'a>> {
        let toolbar::ToolbarUpdate {
            preview_changed,
            refresh,
        } = update;
        let scene_changed = self.file != document.file || self.root != document.root();
        let reset_cycle =
            (scene_changed || preview_changed || self.entering_preview_scene || refresh)
                && self.reset_cycle_choices();
        let reload =
            self.source.as_ref() != document.text || scene_changed || refresh || reset_cycle;
        if refresh {
            tools_desktop::clear_asset_reference_cache();
            self.overlays = Default::default();
            scene::clear_image_cache();
            self.audio.clear_cache();
            crate::animation_view::clear_asset_names();
            self.visuals.assets.clear();
            self.visuals.labels.clear();
            self.visuals.label_keys.clear();
            self.visuals.animations.clear();
            self.playback.restart(ui.input(|input| input.time));
        }
        if reload {
            self.reload(ui.ctx(), document, scene, BTreeMap::new());
        }
        if self.entering_preview_scene {
            self.scroll = Default::default();
            self.playback.restart(ui.input(|input| input.time));
        }
        let (prepared, diagnostics) = match scene.prepare_editor(scene::LIMITS) {
            Ok(result) => result,
            Err(error) => {
                let error = format!("{}: {error:?}", scene.scene);
                ui.colored_label(egui::Color32::LIGHT_RED, &error);
                *status = error;
                return None;
            }
        };

        self.diagnostics(ui, &prepared, &diagnostics, reload);
        if reload {
            self.reload_labels(ui.ctx(), document, &prepared);
        }
        let entering_scene = std::mem::take(&mut self.entering_preview_scene);
        if preview_changed && self.overlay_pass.is_none() {
            self.scene_history.clear();
            if let Some(name) = scene_logic::transition::SceneName::new(&scene.scene) {
                self.scene_history.enter(name);
            }
        }
        if preview_changed || entering_scene {
            if self.preview {
                self.audio.automatic_bgm(document.root(), &prepared.layout);
            } else {
                self.audio.stop();
            }
        }
        if reload || preview_changed || entering_scene {
            let known = prepared
                .layout
                .nodes
                .keys()
                .filter(|reference| matches!(reference.parts().0, Kind::Toggle | Kind::Cycle))
                .map(|reference| reference.as_str().to_owned())
                .collect::<std::collections::BTreeSet<_>>();
            if scene_changed || preview_changed || entering_scene || refresh {
                self.preview_on = prepared.initial_on.clone();
                self.preview_groups.clear();
            } else {
                self.preview_on
                    .retain(|reference| known.contains(reference));
                self.preview_on
                    .extend(prepared.initial_on.difference(&self.preview_known).cloned());
            }
            self.preview_known = known;
            self.pointer.cancel();
            self.playback.press = None;
            self.revision = self.revision.wrapping_add(1);
        }
        if preview_changed || entering_scene {
            self.overlays.reset();
        }
        if self.overlay_pass.is_none()
            && self.preview
            && let Err(error) = self.overlays.sync(document.root(), scene)
        {
            ui.colored_label(egui::Color32::LIGHT_RED, &error);
            *status = error;
        }
        Some(prepared)
    }
}

impl SceneEditor {
    pub(super) fn visible_layers(
        &self,
        prepared: &PreparedDocument<'_>,
        visibility: Option<&scene_logic::visibility::Visibility<'_>>,
    ) -> std::collections::BTreeSet<String> {
        let mut visible = if self.preview || self.sync_preview_visibility {
            visibility
                .as_ref()
                .map(|v| v.nodes.iter().map(|name| (*name).to_owned()).collect())
                .unwrap_or_else(|| prepared.initial_visible.clone())
        } else {
            prepared.initial_visible.clone()
        };
        if !self.preview {
            for (name, shown) in &self.editing.layers.editor_visibility {
                if *shown && !self.sync_preview_visibility {
                    visible.insert(name.clone());
                } else if !*shown {
                    visible.remove(name);
                }
            }
        }

        visible
    }
    pub(super) fn preview_controls(
        &mut self,
        right: &mut egui::Ui,
        document: &Document,
        scene: &SceneDocument,
        prepared: &PreparedDocument<'_>,
        graph: Option<&scene_logic::visibility::Graph<'_>>,
    ) {
        right.horizontal_wrapped(|ui| {
            ui.strong("プレビュー");
            self.playback.controls(ui, &mut self.pointer);
            if ui.button("初期状態").clicked() {
                if self.reset_cycle_choices() {
                    self.reload(ui.ctx(), document, scene, BTreeMap::new());
                }
                self.preview_on = prepared.initial_on.clone();
                self.preview_groups.clear();
                self.pointer.cancel();
                self.preview_scroll = Default::default();
                self.playback.restart(ui.input(|input| input.time));
                self.overlays.reset();
                ui.ctx().request_repaint();
            }
            if ui.button("表示状態を反映").clicked()
                && let Some(graph) = graph
            {
                let on = self.preview_on.iter().map(String::as_str).collect();
                let overrides = self
                    .preview_groups
                    .iter()
                    .map(|(name, visible)| (name.as_str(), *visible))
                    .collect();
                let shown = graph.visibility(&on, &overrides);
                self.editing.layers.editor_visibility = prepared
                    .layout
                    .draw_order()
                    .map(|reference| {
                        (
                            reference.as_str().to_owned(),
                            shown.nodes.contains(reference.as_str()),
                        )
                    })
                    .collect();
                self.sync_preview_visibility = false;
            }
        });
    }
}
