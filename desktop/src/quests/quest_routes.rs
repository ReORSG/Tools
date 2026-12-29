use crate::json_form::set_text;
use eframe::egui;
use serde_json::json;
use std::collections::HashSet;
use tools_desktop::Document;

#[derive(Clone, Copy)]
pub(crate) enum QuestAction {
    Open(u32),
    Create(u32),
}

pub(super) fn quest_button(
    ui: &mut egui::Ui,
    quests: &HashSet<u32>,
    id: u32,
) -> Option<QuestAction> {
    let (label, action) = if quests.contains(&id) {
        ("Questを編集", QuestAction::Open(id))
    } else {
        ("Questを新規作成", QuestAction::Create(id))
    };
    ui.button(label)
        .on_hover_text(format!("Quest ID {id}"))
        .clicked()
        .then_some(action)
}
#[derive(Default)]
pub struct RouteEditor {
    key: String,
    quest_id: String,
    identity: Option<(std::path::PathBuf, Option<(String, String)>)>,
    names: std::collections::BTreeMap<String, Vec<String>>,
    quests: HashSet<u32>,
    quest_labels: Vec<String>,
    query: String,
    registered_query: String,
    missing_only: bool,
    parsed: Option<(String, serde_json::Value)>,
    focus_search: bool,
    candidate_error: String,
    stories: super::story_routes::StoryEditor,
    open_quest: Option<QuestAction>,
}
impl RouteEditor {
    pub(crate) fn focus_search(&mut self) {
        self.focus_search = true;
    }
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let identity = (doc.root().to_owned(), doc.reference.clone());
        if self.identity.as_ref() != Some(&identity)
            || ui.button("Scene・Quest候補を再取得").clicked()
        {
            self.identity = Some(identity);
            self.names.clear();
            self.quests.clear();
            self.quest_labels.clear();
            self.candidate_error.clear();
            self.stories.refresh(doc.root());
            match tools_desktop::other_documents::route_candidates(doc.root()) {
                Ok(names) => self.names = names,
                Err(error) => self.candidate_error = error,
            }
            match tools_desktop::Editor::Quest.files(doc.root()) {
                Ok(files) => {
                    for id in files.iter().filter_map(|file| {
                        tools_core::quest_index::parse_file_name(file.strip_prefix("out/quest/")?)
                    }) {
                        self.quests.insert(id);
                        self.quest_labels.push(id.to_string());
                    }
                }
                Err(error) => self.candidate_error = error,
            }
        }
        if !self.candidate_error.is_empty() {
            ui.label(&self.candidate_error);
        }
        // Keep invalid rows visible for repair. Save and publication validate them separately.
        if self
            .parsed
            .as_ref()
            .is_none_or(|(text, _)| text != &doc.text)
        {
            match tools_core::quest::parse(doc.text.as_bytes()) {
                Ok(routes) => self.parsed = Some((doc.text.clone(), routes)),
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("遷移辞書のJSONを読み込めません。ソース表示・編集で修正してください。{error}"));
                    return;
                }
            }
        }
        let Some((_, routes)) = &mut self.parsed else {
            return;
        };
        let Some(rows) = routes.as_object_mut() else {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "遷移辞書のルートはJSONオブジェクトで入力してください。",
            );
            return;
        };
        if rows
            .keys()
            .any(|key| tools_core::quest_routes::story_sid(key).is_err())
        {
            ui.colored_label(ui.visuals().error_fg_color, "節付きSIDに対応しないストーリー行があります。実在する節へ割り当て直し、無効な行を削除してください。");
        }
        let mut story_change = false;
        egui::CollapsingHeader::new("ストーリーの章・話")
            .default_open(true)
            .open(self.stories.focus_pending().then_some(true))
            .show(ui, |ui| {
                let (changed, open) = self.stories.show(ui, doc.root(), &self.quests, rows);
                story_change = changed;
                self.open_quest = open;
            });
        ui.separator();
        let mut remove = None;
        let mut reassign = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong("登録済みのボタン");
            ui.checkbox(&mut self.missing_only, "クエスト未作成・ID不正のみ");
        });
        crate::list_ui::search(
            ui,
            "registered-routes",
            &mut self.registered_query,
            "登録済みのボタン名・QuestIDを検索",
            std::mem::take(&mut self.focus_search),
            false,
        );
        let query = crate::list_ui::SearchQuery::new(&self.registered_query);
        let registered: Vec<_> = rows
            .iter()
            .filter(|(key, id)| {
                !self.stories.contains_route(key)
                    && (!self.missing_only
                        || id
                            .as_u64()
                            .and_then(|id| u32::try_from(id).ok())
                            .is_none_or(|id| {
                                !self.quests.contains(&id)
                                    || tools_core::quest_routes::hall_label(id).is_err()
                            }))
                    && (query.is_empty()
                        || query
                            .matches(&format!("{} {id}", route_label(key, self.names.get(*key)))))
            })
            .collect();
        ui.label(format!(
            "表示 {}件（ストーリーを含む登録総数 {}件）",
            registered.len(),
            rows.len()
        ));
        egui::ScrollArea::vertical()
            .id_salt("registered-route-rows")
            .max_height(180.0)
            .show_rows(ui, 26.0, registered.len(), |ui, range| {
                for (key, id) in &registered[range] {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("削除").clicked() {
                                remove = Some((*key).clone());
                            }
                            if self.names.contains_key(*key)
                                && !key.starts_with("story/")
                                && ui.button("割当変更").clicked()
                            {
                                self.key.clone_from(key);
                                self.quest_id = id.to_string();
                                reassign = true;
                            }
                            if tools_core::quest_routes::story_sid(key).is_err() {
                                ui.weak("節SIDが不正");
                            } else if let Some(id) =
                                id.as_u64().and_then(|id| u32::try_from(id).ok())
                            {
                                match tools_core::quest_routes::hall_label(id) {
                                    Err(error) => {
                                        ui.weak("未割当ID").on_hover_text(error);
                                    }
                                    Ok(label) => {
                                        if let Some(action) = quest_button(ui, &self.quests, id) {
                                            self.open_quest = Some(action);
                                        }
                                        if let Some(label) = label {
                                            ui.label(format!("クー館 {label}"));
                                        }
                                    }
                                }
                            }
                            ui.label(id.to_string());
                            crate::list_ui::path_label(ui, &route_label(key, self.names.get(*key)));
                        });
                    });
                }
            });
        let mut changed = story_change;
        if let Some(key) = remove {
            rows.shift_remove(&key);
            if self.key == key {
                self.key.clear();
                self.quest_id.clear();
            }
            changed = true;
        }
        ui.separator();
        ui.strong("未登録のボタン");
        crate::list_ui::search(
            ui,
            "route-candidates",
            &mut self.query,
            "Sceneボタン名を検索",
            false,
            false,
        );
        let query = crate::list_ui::SearchQuery::new(&self.query);
        let names = self
            .names
            .iter()
            .filter(|(name, groups)| {
                !rows.contains_key(*name)
                    && (query.is_empty() || query.matches(&route_label(name, Some(groups))))
            })
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt("route-name-candidates")
            .max_height(160.0)
            .show_rows(ui, 22.0, names.len(), |ui, range| {
                for (name, groups) in &names[range] {
                    let label = route_label(name, Some(groups));
                    if crate::list_ui::navigation_row(ui, &label, self.key == **name, &label)
                        .clicked()
                    {
                        self.key = (*name).clone();
                        self.quest_id.clear();
                    }
                }
            });
        ui.separator();
        if self.key.is_empty() {
            ui.weak("未登録のボタンを選ぶか、登録済みの「割当変更」を押してください。");
        } else {
            let target = if let Some(id) = rows.get(&self.key) {
                format!("{} の割当変更（現在のID {id}）", self.key)
            } else {
                format!("{} の新規割当", self.key)
            };
            ui.strong(target);
            if ui.small_button("選択を解除").clicked() {
                self.key.clear();
                self.quest_id.clear();
            }
        }
        ui.horizontal_wrapped(|ui| {
            let items: Vec<_> = self
                .quest_labels
                .iter()
                .map(|key| crate::list_ui::Item {
                    key,
                    label: key,
                    tooltip: key,
                })
                .collect();
            let width = ui.available_width().min(180.0);
            if let Some(id) = crate::widgets::choice_picker::choose(
                ui,
                "route-quest-id",
                "既存のQuestを選択",
                Some(&self.quest_id),
                &items,
                width,
            ) {
                self.quest_id = id;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.quest_id)
                    .hint_text("Quest ID")
                    .desired_width(100.0),
            );
            let id =
                tools_core::quest_index::parse_file_name(&format!("{}.json", self.quest_id.trim()));
            if self.names.contains_key(&self.key)
                && !self.key.starts_with("story/")
                && let Some(id) = id
            {
                match tools_core::quest_routes::hall_label(id) {
                    Ok(Some(label)) => {
                        ui.label(format!("クー館 {label}"));
                    }
                    Ok(None) => {}
                    Err(error) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                        return;
                    }
                }
                if self.quests.contains(&id) {
                    let current = rows.get(&self.key);
                    let action = if current.is_some() {
                        "割当を変更"
                    } else {
                        "ルートを追加"
                    };
                    if ui
                        .add_enabled(
                            current.and_then(|value| value.as_u64()) != Some(u64::from(id)),
                            egui::Button::new(action),
                        )
                        .clicked()
                    {
                        rows.insert(std::mem::take(&mut self.key), json!(id));
                        self.quest_id.clear();
                        changed = true;
                    }
                } else if let Some(action) = quest_button(ui, &self.quests, id) {
                    self.open_quest = Some(action);
                }
            } else if id.is_none() && !self.quest_id.trim().is_empty() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "クエストIDを確認してください。",
                );
            }
            if reassign {
                ui.scroll_to_cursor(Some(egui::Align::Max));
            }
        });

        if changed {
            set_text(doc, routes, status);
            self.parsed = None;
        }
    }

    pub(crate) fn take_open_quest(&mut self) -> Option<QuestAction> {
        let action = self.open_quest.take();
        if action.is_some() {
            self.identity = None;
        }
        action
    }

    pub(crate) fn focus_story(&mut self, sid: u32) {
        self.stories.focus(sid);
    }
}

fn route_label(name: &str, groups: Option<&Vec<String>>) -> String {
    match groups.filter(|groups| !groups.is_empty()) {
        Some(groups) => format!("{name} [{}]", groups.join("、")),
        None => name.to_owned(),
    }
}
