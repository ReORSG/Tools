use crate::scene_view::{SceneDocument, Value, egui, properties::transition_editor};
use scene_logic::document::TransitionBinding;
use serde_json::json;

#[derive(Default)]
pub(in crate::scene_view) struct BackgroundEditor {
    requested: bool,
    draft: Option<Draft>,
    transition: transition_editor::TransitionEditor,
}

struct Draft {
    enabled: bool,
    button: Value,
}

impl BackgroundEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.requested || self.draft.is_some()
    }

    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        scene: &SceneDocument,
        value: &mut Value,
        status: &mut String,
    ) -> bool {
        if std::mem::take(&mut self.requested) {
            let Some(background) = scene.assets.background.get("main") else {
                *status = "先に背景画像を設定してください。".into();
                return false;
            };
            self.draft = Some(Draft {
                enabled: background.get("button").is_some(),
                button: background
                    .get("button")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            });
            self.transition = Default::default();
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let response =
            egui::Modal::new(egui::Id::new("scene-background-action")).show(ui.ctx(), |ui| {
                ui.heading("背景ボタンの動作");
                ui.checkbox(&mut draft.enabled, "背景全体をクリック可能にする");
                if draft.enabled {
                    let mut se = draft.button["se"].as_str().unwrap_or_default().to_owned();
                    let items = std::iter::once(crate::list_ui::Item {
                        key: "",
                        label: "SEなし",
                        tooltip: "SEなし",
                    })
                    .chain(scene.assets.se.keys().map(|name| crate::list_ui::Item {
                        key: name,
                        label: name,
                        tooltip: name,
                    }))
                    .collect::<Vec<_>>();
                    let width = 260.0_f32.min(ui.available_width());
                    if let Some(name) = crate::widgets::choice_picker::choose(
                        ui,
                        "background-se",
                        if se.is_empty() { "SEなし" } else { &se },
                        Some(&se),
                        &items,
                        width,
                    ) {
                        se = name;
                    }
                    if se.is_empty() {
                        if let Some(fields) = draft.button.as_object_mut() {
                            fields.shift_remove("se");
                        }
                    } else {
                        draft.button["se"] = json!(se);
                    }
                    self.transition.show(ui, root, &mut draft.button, status);
                }
                ui.horizontal(|ui| {
                    (
                        ui.button("適用").clicked(),
                        ui.button("キャンセル").clicked(),
                    )
                })
                .inner
            });
        if response.inner.0 {
            if draft.enabled
                && let Some(transition) = draft.button.get("transition")
                && let Err(error) = TransitionBinding::parse(transition)
            {
                *status = format!("{error:?}");
                return false;
            }
            if let Some(record) = value["assets"]["background"]["main"].as_object_mut() {
                if draft.enabled {
                    record.insert("button".into(), draft.button.clone());
                } else {
                    record.shift_remove("button");
                }
            }
            self.draft = None;
            status.clear();
            return true;
        }
        if response.inner.1 || response.should_close() {
            self.draft = None;
        }
        false
    }
}
