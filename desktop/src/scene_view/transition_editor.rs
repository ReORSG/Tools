use super::*;
use scene_logic::document::TransitionBinding;

#[derive(Default)]
pub(super) struct TransitionEditor {
    open_requested: bool,
    draft: Option<Draft>,
}
struct Draft {
    mode: usize,
    scene: String,
    routes: Vec<(String, String)>,
    candidates: Vec<String>,
    error: String,
}
impl TransitionEditor {
    pub(super) fn request_open(&mut self) {
        self.open_requested = true;
    }
    pub(super) fn active(&self) -> bool {
        self.draft.is_some()
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        record: &mut Value,
        status: &mut String,
    ) -> bool {
        ui.separator();
        ui.strong("シーン遷移");
        let current = &record["transition"];
        match current["mode"].as_str() {
            Some("normal") => {
                ui.label(format!(
                    "通常遷移: {}",
                    current["scene"].as_str().unwrap_or_default()
                ));
            }
            Some("conditional") => {
                ui.label(format!(
                    "条件付き: {}件",
                    current["routes"].as_array().map_or(0, Vec::len)
                ));
            }
            _ => {
                ui.label("未設定");
            }
        }
        if std::mem::take(&mut self.open_requested) || ui.button("シーン遷移を登録／編集").clicked()
        {
            let mode = match current["mode"].as_str() {
                Some("normal") => 1,
                Some("conditional") => 2,
                _ => 0,
            };
            let routes = current["routes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| {
                    (
                        row["condition"].as_str().unwrap_or_default().into(),
                        row["scene"].as_str().unwrap_or_default().into(),
                    )
                })
                .collect();
            let mut draft = Draft {
                mode,
                scene: current["scene"].as_str().unwrap_or_default().into(),
                routes,
                candidates: Vec::new(),
                error: String::new(),
            };
            draft.load(root);
            self.draft = Some(draft);
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let response =
            egui::Modal::new(egui::Id::new("scene-transition-edit")).show(ui.ctx(), |ui| {
                ui.heading("シーン遷移を編集");
                ui.horizontal(|ui| {
                    for (mode, label) in ["なし（解除）", "通常遷移", "条件付き遷移"]
                        .into_iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut draft.mode, mode, label);
                    }
                    if ui.button("候補を再取得").clicked() {
                        draft.load(root);
                    }
                });
                if draft.mode == 1 {
                    destination(ui, "normal", &mut draft.scene, &draft.candidates);
                }
                if draft.mode == 2 {
                    draft.route_fields(ui);
                }
                if !draft.error.is_empty() {
                    ui.label(&draft.error);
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
            let value = match draft.mode {
                0 => None,
                1 => Some(serde_json::json!({"mode":"normal","scene":draft.scene})),
                _ => Some(
                    serde_json::json!({"mode":"conditional","routes":draft.routes.iter().map(|(condition,scene)|serde_json::json!({"condition":condition,"scene":scene})).collect::<Vec<_>>() }),
                ),
            };
            if let Some(value) = value {
                if let Err(error) = TransitionBinding::parse(&value) {
                    draft.error = format!("{error:?}");
                    return false;
                }
                record["transition"] = value;
            } else if let Some(fields) = record.as_object_mut() {
                fields.shift_remove("transition");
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
impl Draft {
    fn load(&mut self, root: &std::path::Path) {
        match tools_desktop::Editor::Scene.files(root) {
            Ok(files) => {
                self.candidates = files
                    .into_iter()
                    .filter_map(|file| {
                        file.strip_prefix("out/scene/")?
                            .strip_suffix(".json")
                            .map(str::to_owned)
                    })
                    .collect();
                self.error.clear();
            }
            Err(error) => self.error = error,
        }
    }
    fn route_fields(&mut self, ui: &mut egui::Ui) {
        ui.label("条件を上から順に評価します。");
        if ui
            .add_enabled(self.routes.len() < 64, egui::Button::new("条件を追加"))
            .clicked()
        {
            self.routes.push((String::new(), String::new()));
        }
        let mut remove = None;
        let mut swap = None;
        let count = self.routes.len();
        egui::ScrollArea::vertical()
            .max_height(350.0)
            .show(ui, |ui| {
                for (index, (condition, scene)) in self.routes.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            ui.label((index + 1).to_string());
                            ui.add(
                                egui::TextEdit::singleline(condition)
                                    .hint_text("条件名（英字・_）")
                                    .desired_width(170.0),
                            );
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                swap = Some((index, index - 1));
                            }
                            if ui
                                .add_enabled(index + 1 < count, egui::Button::new("↓"))
                                .clicked()
                            {
                                swap = Some((index, index + 1));
                            }
                            if ui.button("削除").clicked() {
                                remove = Some(index);
                            }
                        });
                        destination(ui, index, scene, &self.candidates);
                        ui.separator();
                    });
                }
            });
        if let Some(index) = remove {
            self.routes.remove(index);
        } else if let Some((a, b)) = swap {
            self.routes.swap(a, b);
        }
    }
}
fn destination(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    scene: &mut String,
    candidates: &[String],
) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(scene)
                .hint_text("遷移先シーン名")
                .desired_width(190.0),
        );
        egui::ComboBox::from_id_salt(id)
            .selected_text("保存済みシーンから選択")
            .show_ui(ui, |ui| {
                for name in candidates {
                    ui.selectable_value(scene, name.clone(), name);
                }
            });
    });
}
