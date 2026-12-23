use crate::scene_view::{Value, egui};
use crate::widgets::scene_browser::SceneBrowser;
use scene_logic::document::TransitionBinding;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::scene_view) struct TransitionEditor {
    open_requested: bool,
    draft: Option<Draft>,
}
struct Draft {
    mode: usize,
    scene: String,
    routes: Vec<(String, String)>,
    candidates: BTreeMap<String, String>,
    browser: SceneBrowser,
    active_route: usize,
    error: String,
}
impl TransitionEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.open_requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.draft.is_some()
    }
    pub(in crate::scene_view) fn show(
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
            Some("back") => {
                ui.label("戻る遷移");
            }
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
                Some("back") => 3,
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
                candidates: BTreeMap::new(),
                browser: Default::default(),
                active_route: 0,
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
                ui.set_width((ui.ctx().screen_rect().width() - 48.0).clamp(1.0, 900.0));
                ui.heading("シーン遷移を編集");
                ui.horizontal(|ui| {
                    for (mode, label) in ["なし（解除）", "通常遷移", "条件付き遷移", "戻る"]
                        .into_iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut draft.mode, mode, label);
                    }
                    if ui.button("候補を再取得").clicked() {
                        draft.load(root);
                    }
                });
                if matches!(draft.mode, 1 | 2) {
                    let fields = |draft: &mut Draft, ui: &mut egui::Ui| {
                        if draft.mode == 1 {
                            ui.label("遷移先");
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.scene)
                                    .hint_text("遷移先シーン名")
                                    .desired_width(ui.available_width()),
                            );
                        } else {
                            draft.route_fields(ui);
                        }
                    };
                    if ui.available_width() >= 640.0 {
                        ui.columns(2, |columns| {
                            fields(draft, &mut columns[0]);
                            draft.destination_browser(&mut columns[1]);
                        });
                    } else {
                        fields(draft, ui);
                        draft.destination_browser(ui);
                    }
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
                3 => Some(serde_json::json!({"mode":"back"})),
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
        match tools_desktop::scene_catalog::catalogue(root, None) {
            Ok(files) => {
                self.candidates = files;
                let current = if self.mode == 1 {
                    &self.scene
                } else {
                    self.routes
                        .get(self.active_route)
                        .map(|(_, scene)| scene)
                        .unwrap_or(&self.scene)
                };
                if self.candidates.contains_key(current) {
                    self.browser.reveal(current);
                }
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
            self.active_route = self.routes.len() - 1;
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
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(scene)
                                    .hint_text("遷移先シーン名")
                                    .desired_width(170.0),
                            );
                            if ui
                                .selectable_label(self.active_route == index, "遷移先を選択")
                                .clicked()
                            {
                                self.active_route = index;
                                if self.candidates.contains_key(scene) {
                                    self.browser.reveal(scene);
                                }
                            }
                        });
                        ui.separator();
                    });
                }
            });
        if let Some(index) = remove {
            self.routes.remove(index);
            if self.active_route > index {
                self.active_route -= 1;
            }
            self.active_route = self.active_route.min(self.routes.len().saturating_sub(1));
        } else if let Some((a, b)) = swap {
            self.routes.swap(a, b);
            if self.active_route == a {
                self.active_route = b;
            } else if self.active_route == b {
                self.active_route = a;
            }
        }
    }

    fn destination_browser(&mut self, ui: &mut egui::Ui) {
        let Some(selected) = (if self.mode == 1 {
            Some(&mut self.scene)
        } else {
            self.routes
                .get_mut(self.active_route)
                .map(|(_, scene)| scene)
        }) else {
            ui.label("条件を追加してください。");
            return;
        };
        ui.strong(if self.mode == 1 {
            "遷移先シーン".to_owned()
        } else {
            format!("条件 {} の遷移先", self.active_route + 1)
        });
        if let Some(name) =
            self.browser
                .show(ui, self.candidates.keys().map(String::as_str), selected)
        {
            *selected = name;
        }
    }
}
