use crate::json_form::set_text;
use eframe::egui;
use serde_json::json;
use tools_desktop::Document;
#[derive(Default)]
pub struct RouteEditor {
    key: String,
    id: u32,
    identity: Option<(std::path::PathBuf, Option<(String, String)>)>,
    names: Vec<String>,
    quests: Vec<u32>,
    query: String,
    registered_query: String,
    candidate_error: String,
    stories: super::story_routes::StoryEditor,
    open_quest: Option<u32>,
}
impl RouteEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let identity = (doc.root().to_owned(), doc.reference.clone());
        if self.identity.as_ref() != Some(&identity)
            || ui.button("Scene・Quest候補を再取得").clicked()
        {
            self.identity = Some(identity);
            self.names.clear();
            self.quests.clear();
            self.candidate_error.clear();
            self.stories.refresh(doc.root());
            match tools_desktop::other_documents::route_candidates(doc.root()) {
                Ok(names) => self.names = names,
                Err(error) => self.candidate_error = error,
            }
            match tools_desktop::Editor::Quest.files(doc.root()) {
                Ok(files) => {
                    self.quests = files
                        .iter()
                        .filter_map(|file| {
                            tools_core::quest_index::parse_file_name(
                                file.strip_prefix("out/quest/")?,
                            )
                        })
                        .collect()
                }
                Err(error) => self.candidate_error = error,
            }
        }
        if !self.candidate_error.is_empty() {
            ui.label(&self.candidate_error);
        }
        let Ok(mut routes) = tools_core::quest_routes::parse(doc.text.as_bytes()) else {
            return;
        };
        let Some(rows) = routes.as_object_mut() else {
            return;
        };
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
        crate::list_ui::search(
            ui,
            "registered-routes",
            &mut self.registered_query,
            "登録済みのボタン名・QuestIDを検索",
            false,
            false,
        );
        let query = crate::list_ui::SearchQuery::new(&self.registered_query);
        let registered: Vec<_> = rows
            .iter()
            .filter(|(key, id)| {
                !self.stories.contains_route(key) && query.matches(&format!("{key} {id}"))
            })
            .collect();
        ui.label(format!("登録済み {} / {}件", registered.len(), rows.len()));
        egui::ScrollArea::vertical().max_height(180.0).show_rows(
            ui,
            26.0,
            registered.len(),
            |ui, range| {
                for (key, id) in &registered[range] {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("削除").clicked() {
                                remove = Some((*key).clone());
                            }
                            ui.label(id.to_string());
                            crate::list_ui::path_label(ui, key);
                        });
                    });
                }
            },
        );
        let mut changed = story_change;
        if let Some(key) = remove {
            rows.shift_remove(&key);
            changed = true;
        }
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
            .filter(|name| query.matches(name) && !rows.contains_key(*name))
            .collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt("route-name-candidates")
            .max_height(160.0)
            .show_rows(ui, 22.0, names.len(), |ui, range| {
                for name in &names[range] {
                    if crate::list_ui::navigation_row(ui, name, self.key == **name, name).clicked()
                    {
                        self.key = (*name).clone();
                    }
                }
            });
        ui.horizontal(|ui| {
            let keys: Vec<_> = self.quests.iter().map(u32::to_string).collect();
            let items: Vec<_> = keys
                .iter()
                .map(|key| crate::list_ui::Item {
                    key,
                    label: key,
                    tooltip: key,
                })
                .collect();
            let selected = self.id.to_string();
            let width = ui.available_width().min(180.0);
            if let Some(id) = crate::widgets::choice_picker::choose(
                ui,
                "route-quest-id",
                if self.id == 0 {
                    "Questを選択"
                } else {
                    &selected
                },
                Some(&selected),
                &items,
                width,
            ) && let Ok(id) = id.parse()
            {
                self.id = id;
            }
            if ui
                .add_enabled(
                    self.names.contains(&self.key)
                        && !self.key.starts_with("story/")
                        && self.quests.contains(&self.id),
                    egui::Button::new("ルートを追加"),
                )
                .clicked()
            {
                if rows.contains_key(&self.key) {
                    *status = "Duplicate route key".into();
                } else {
                    rows.insert(self.key.clone(), json!(self.id));
                    changed = true;
                }
            }
            crate::list_ui::path_label(ui, &self.key);
        });
        if changed {
            set_text(doc, &routes, status);
        }
    }

    pub(crate) fn take_open_quest(&mut self) -> Option<u32> {
        self.open_quest.take()
    }

    pub(crate) fn focus_story(&mut self, sid: u32) {
        self.stories.focus(sid);
    }
}
