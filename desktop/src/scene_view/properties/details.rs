use crate::scene_view::{
    Document, Draft, SceneDocument, SceneEditor, Value,
    commands::{conversion, groups},
    egui,
    properties::{effect_editor, inspector},
    scene,
};
use scene_logic::document::PreparedDocument;

impl SceneEditor {
    pub(in crate::scene_view) fn details(
        &mut self,
        right: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
        scene: &SceneDocument,
        prepared: &PreparedDocument<'_>,
        draft: Draft,
    ) {
        let Draft {
            mut value,
            mut changed,
        } = draft;
        if self.editing.effect_editor.as_ref().is_some_and(|editor| {
            self.editing.layers.selected.as_ref() != Some(&editor.owner)
                || self.editing.layers.locked.contains(&editor.owner)
                || !prepared.layout.nodes.contains_key(&editor.owner)
        }) {
            self.editing.effect_editor = None;
        }
        self.embedded_preview(right, document, status);
        right.separator();
        right.strong("詳細設定");
        egui::ScrollArea::vertical()
            .id_salt("scene-inspector")
            .show(right, |ui| {
                if let Some(reference) = self.editing.layers.selected.clone() {
                    ui.label(egui::RichText::new(reference.as_str()).strong());
                    if self.editing.layers.locked.contains(&reference) {
                        ui.label("ロック中（レイヤー一覧で解除）");
                        return;
                    }
                    if !changed
                        && effect_editor::supported(reference.parts().0)
                        && let Some(record) =
                            scene::record(value.to_mut(), &reference, &prepared.layout)
                    {
                        changed = effect_editor::show(
                            ui,
                            document.root(),
                            scene,
                            &reference,
                            record,
                            &mut self.editing.effect_editor,
                        );
                        if changed {
                            return;
                        }
                    }
                    if !changed
                        && let Some(result) = groups::layer_controls(ui, scene, &value, &reference)
                    {
                        match result {
                            Ok(next) => {
                                value = std::borrow::Cow::Owned(next);
                                changed = true;
                            }
                            Err(error) => *status = error,
                        }
                    }
                    if !changed
                        && let Some((next, selected)) =
                            conversion::show(ui, document.root(), scene, &reference, &value, status)
                    {
                        value = std::borrow::Cow::Owned(next);
                        self.editing.layers.selected_roots =
                            std::collections::BTreeSet::from([selected.clone()]);
                        self.editing.layers.selected = Some(selected);
                        changed = true;
                        return;
                    }
                    if !changed
                        && let Some(next) = self.editing.event_editor.show(
                            ui,
                            document.root(),
                            scene,
                            &value,
                            &reference,
                            status,
                        )
                    {
                        value = std::borrow::Cow::Owned(next);
                        changed = true;
                        return;
                    }
                } else {
                    ui.label("キャンバスまたはレイヤーから要素を選択してください。");
                }

                if let Some(reference) = self.editing.layers.selected.as_ref()
                    && let Some((_, animation)) = self.visuals.animations.get_mut(reference)
                {
                    animation.show_dynamic_controls(
                        ui,
                        document.root(),
                        &mut self.visuals.next_animation_texture,
                    );
                }
                if self.editing.layers.selected.is_some() {
                    changed |= self.edit_record(ui, document, prepared, value.to_mut(), status);
                }
                if !self.error.is_empty() {
                    ui.collapsing("素材の読み込みエラー", |ui| {
                        ui.label(&self.error);
                    });
                }
            });
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
    }

    fn edit_record(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        prepared: &PreparedDocument<'_>,
        value: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        if let Some(reference) = self.editing.layers.selected.as_ref().cloned()
            && let Some(record) = scene::record(value, &reference, &prepared.layout)
        {
            changed |= ui
                .push_id((&document.file, reference.as_str()), |ui| {
                    inspector::inspector(
                        ui,
                        record,
                        reference.parts().0 == scene_logic::edit::Kind::Image,
                        status,
                    )
                })
                .inner;
            if let Some(kind) = self
                .editing
                .layers
                .selected
                .as_ref()
                .map(|reference| reference.parts().0)
            {
                changed |= self.replace_material(ui, document.root(), record, kind, status);
                if kind == scene_logic::edit::Kind::Button {
                    changed |=
                        self.editing
                            .transition_editor
                            .show(ui, document.root(), record, status);
                }
                if !matches!(
                    kind,
                    scene_logic::edit::Kind::Background
                        | scene_logic::edit::Kind::Bgm
                        | scene_logic::edit::Kind::Se
                ) {
                    changed |= self
                        .editing
                        .text_editor
                        .show(ui, document.root(), record, status);
                }
            }
            if let Some(reference) = self.editing.layers.selected.as_ref() {
                changed |=
                    self.editing
                        .source_editor
                        .show(ui, document.root(), reference, record, status);
            }
            if let Some(reference) = self.editing.layers.selected.as_ref()
                && reference.parts().0 == scene_logic::edit::Kind::Window
            {
                changed |=
                    self.editing
                        .window_editor
                        .show(ui, document.root(), reference, record, status);
            }
            changed |= self.editing.uv_editor.show(
                ui,
                document.root(),
                record,
                self.editing
                    .layers
                    .selected
                    .as_ref()
                    .is_some_and(|r| r.parts().0 == scene_logic::edit::Kind::Image),
                status,
            );
            ui.push_id((&document.file, reference.as_str(), "asset-json"), |ui| {
                ui.collapsing("詳細プロパティ（JSON）", |ui| {
                    changed |=
                        crate::json_editor::show(ui, record, ui.id().with("asset-property-tree"));
                });
            });
        }

        changed
    }
}
