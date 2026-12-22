use crate::scene_view::{Value, egui};
use scene_logic::document::TransitionBinding;
use std::collections::{BTreeMap, BTreeSet};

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
    folder: String,
    filter: String,
    active_route: usize,
    search_all: bool,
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
                folder: String::new(),
                filter: String::new(),
                active_route: 0,
                search_all: false,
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
                if let Some(file) = self.candidates.get(current) {
                    self.folder = tools_desktop::scene_catalog::folder(file).into();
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
                                if let Some(file) = self.candidates.get(scene) {
                                    self.folder = tools_desktop::scene_catalog::folder(file).into();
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
        use tools_desktop::scene_catalog;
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
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.folder.is_empty(), egui::Button::new("上へ"))
                .clicked()
            {
                self.folder = self
                    .folder
                    .rsplit_once('/')
                    .map_or("", |(parent, _)| parent)
                    .to_owned();
            }
        });
        if let Some(folder) =
            crate::list_ui::folder_path(ui, &format!("scene/{}", self.folder), "scene")
        {
            self.folder = folder
                .strip_prefix("scene")
                .unwrap_or_default()
                .trim_start_matches('/')
                .into();
            self.search_all = false;
        }
        let mut folders = BTreeSet::new();
        for file in self.candidates.values() {
            let mut folder = scene_catalog::folder(file);
            while !folder.is_empty() {
                let parent = folder.rsplit_once('/').map_or("", |(parent, _)| parent);
                if parent == self.folder {
                    folders.insert(folder.to_owned());
                    break;
                }
                folder = parent;
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("transition-folders")
            .max_height(160.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for folder in folders {
                    if crate::list_ui::navigation_row(
                        ui,
                        &format!("📁 {}", folder.rsplit('/').next().unwrap_or_default()),
                        false,
                        &folder,
                    )
                    .clicked()
                    {
                        self.folder = folder;
                        self.search_all = false;
                    }
                }
            });
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("シーン名を検索")
                .desired_width(f32::INFINITY),
        );
        ui.checkbox(&mut self.search_all, "全フォルダーから検索");
        let query = self.filter.to_lowercase();
        let files = self
            .candidates
            .iter()
            .filter(|(name, file)| {
                (self.search_all || scene_catalog::folder(file) == self.folder)
                    && (name.to_lowercase().contains(&query)
                        || file.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        ui.label(format!("{}件", files.len()));
        egui::ScrollArea::vertical()
            .id_salt("transition-scenes")
            .max_height(280.0)
            .show_rows(ui, 28.0, files.len(), |ui, range| {
                for (name, file) in &files[range] {
                    let label = if self.search_all {
                        file.strip_prefix("out/scene/").unwrap_or(file)
                    } else {
                        name.as_str()
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 28.0],
                            egui::Button::new(label)
                                .selected(selected.as_str() == name.as_str())
                                .wrap_mode(egui::TextWrapMode::Truncate),
                        )
                        .on_hover_text(file.as_str())
                        .clicked()
                    {
                        *selected = name.to_string();
                    }
                }
            });
    }
}
