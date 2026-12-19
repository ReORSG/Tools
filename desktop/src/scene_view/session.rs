use super::*;
use scene_logic::document::PreparedDocument;

use scene_logic::document::{DocumentLoadError, DocumentPrepareError};

pub(super) fn placeholder(
    ctx: &egui::Context,
    prepared: &PreparedDocument<'_>,
    reference: &AssetRef,
) -> Ready {
    let node = &prepared.layout.nodes[reference];
    let id = prepared
        .layout
        .nodes
        .keys()
        .position(|key| key == reference)
        .unwrap_or_default() as u32;
    resources::placeholder(ctx, reference, node.data, id, node.data.clone())
}
impl SceneEditor {
    pub(super) fn open_draft(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        status: &mut String,
    ) -> Option<(Value, SceneDocument)> {
        if self.entering_preview_scene {
            self.audio.begin_scene();
        }
        if self.root != document.root() || self.file != document.file {
            if !self.entering_preview_scene {
                self.audio.stop();
            }
            self.editing.group_panel = Default::default();
        }
        let parsed =
            tools_core::json::parse(document.text.as_bytes(), tools_platform::read::MAX_READ)
                .and_then(|value| {
                    SceneDocument::from_value(value.clone(), None).map(|scene| (value, scene))
                });
        match parsed {
            Ok(pair) => Some(pair),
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
                ) || self.assets.get(reference).is_some_and(|ready| ready.failed)
                {
                    continue;
                }
                self.animations.remove(reference);
                self.assets.insert(
                    reference.clone(),
                    placeholder(ui.ctx(), prepared, reference),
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
        let reload = self.source != document.text || scene_changed || refresh;
        if refresh {
            self.overlays = Default::default();
            scene::clear_image_cache();
            self.audio.clear_cache();
            crate::animation_view::clear_asset_names();
            self.assets.clear();
            self.labels.clear();
            self.label_keys.clear();
            self.animations.clear();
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
                .filter(|reference| reference.parts().0 == Kind::Toggle)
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
            self.overlays.reset(ui.ctx());
        }
        if self.overlay_pass.is_none()
            && self.preview
            && let Err(error) = self.overlays.sync(ui.ctx(), document.root(), scene)
        {
            ui.colored_label(egui::Color32::LIGHT_RED, &error);
            *status = error;
        }
        Some(prepared)
    }
}
