use crate::scene_view::{AssetRef, Kind, SceneDocument, Value, egui, preview::audio::AudioPanel};
use scene_logic::asset::{AssetPath, PathUse};
use std::path::Path;

pub(in crate::scene_view) fn supported(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Button | Kind::Toggle | Kind::Cycle | Kind::Animation
    )
}

pub(in crate::scene_view) struct EffectEditor {
    pub(in crate::scene_view) owner: AssetRef,
    selected: String,
    query: String,
    audio: AudioPanel,
}

impl EffectEditor {
    pub(in crate::scene_view) fn new(owner: &AssetRef, record: &Value) -> Self {
        Self {
            owner: owner.clone(),
            selected: record["se"].as_str().unwrap_or_default().into(),
            query: String::new(),
            audio: AudioPanel::default(),
        }
    }

    fn choices(&mut self, ui: &mut egui::Ui, root: &Path, scene: &SceneDocument) {
        let effects = &scene.assets.se;
        if effects.is_empty() {
            ui.label("登録済みのSEがありません。キャンバスを右クリックし「素材を追加」→「SEを登録」で音声を追加してください。");
        } else {
            crate::list_ui::search(
                ui,
                "effect-filter",
                &mut self.query,
                "登録名・ファイル名を検索",
                false,
                false,
            );
        }
        let query = crate::list_ui::SearchQuery::new(&self.query);
        let mut choice = None;
        if ui
            .selectable_label(self.selected.is_empty(), "SEなし")
            .clicked()
        {
            choice = Some("");
        }
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for (name, sound) in effects {
                    let path = sound["file"].as_str().unwrap_or_default();
                    if (query.matches(name) || query.matches(path))
                        && ui
                            .selectable_label(self.selected == *name, name)
                            .on_hover_text(path)
                            .clicked()
                    {
                        choice = Some(name.as_str());
                    }
                }
            });
        if let Some(name) = choice
            && name != self.selected
        {
            self.audio.stop();
            self.selected = name.to_owned();
        }
        ui.separator();
        if let Some(sound) = effects.get(&self.selected) {
            ui.label(format!("選択中のSE　{}", self.selected));
            if let Some(file) = sound["file"].as_str()
                && let Ok(path) = AssetPath::new(file, PathUse::Runtime)
            {
                crate::list_ui::path_label(ui, file);
                self.audio.audition(ui, root, path.relative());
            }
        } else if !self.selected.is_empty() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("未登録のSEです　{}", self.selected),
            );
        }
    }
}

pub(in crate::scene_view) fn show(
    ui: &mut egui::Ui,
    root: &Path,
    scene: &SceneDocument,
    reference: &AssetRef,
    record: &mut Value,
    editor: &mut Option<EffectEditor>,
) -> bool {
    let current = record["se"].as_str().unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        if ui.button("SEを設定").clicked() {
            *editor = Some(EffectEditor::new(reference, record));
        }
        ui.label(if current.is_empty() {
            "SEなし"
        } else {
            current
        });
    });
    let Some(draft) = editor.as_mut() else {
        return false;
    };
    let response = egui::Modal::new(egui::Id::new("asset-effect")).show(ui.ctx(), |ui| {
        ui.set_width(400.0_f32.min(ui.available_width()));
        ui.heading(format!("SEを設定　{}", reference.parts().1));
        draft.choices(ui, root, scene);
        let valid = draft.selected.is_empty() || scene.assets.se.contains_key(&draft.selected);
        ui.horizontal(|ui| {
            (
                ui.add_enabled(valid, egui::Button::new("適用")).clicked(),
                ui.button("キャンセル").clicked(),
            )
        })
        .inner
    });
    if response.inner.0 {
        let selected = std::mem::take(&mut draft.selected);
        *editor = None;
        if selected != current
            && let Some(fields) = record.as_object_mut()
        {
            if selected.is_empty() {
                fields.shift_remove("se");
            } else {
                fields.insert("se".into(), Value::String(selected));
            }
            return true;
        }
    } else if response.inner.1 || response.should_close() {
        *editor = None;
    }
    false
}
