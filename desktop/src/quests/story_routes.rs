use eframe::egui;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use tools_core::quest_routes::{StoryPage, story_coordinate};
use tools_desktop::{Document, Editor, other_documents};

#[derive(Default)]
pub(super) struct StoryEditor {
    root: PathBuf,
    parts: Vec<other_documents::StoryPart>,
    ids: BTreeSet<u32>,
    error: String,
    part: usize,
    chapter: usize,
    focus: Option<u32>,
    unassigned_only: bool,
}

impl StoryEditor {
    pub(super) fn refresh(&mut self, root: &Path) {
        self.root = root.to_owned();
        match other_documents::story_catalogue(root) {
            Ok(parts) => {
                self.ids = parts
                    .iter()
                    .flat_map(|part| &part.chapters)
                    .flat_map(|chapter| &chapter.episodes)
                    .map(|episode| episode.sid)
                    .collect();
                self.parts = parts;
                self.error.clear();
            }
            Err(error) => {
                self.parts.clear();
                self.ids.clear();
                self.error = error;
            }
        }
    }

    pub(super) fn focus(&mut self, sid: u32) {
        self.focus = Some(sid);
        self.unassigned_only = false;
    }

    pub(super) fn focus_pending(&self) -> bool {
        self.focus.is_some()
    }

    pub(super) fn contains_route(&self, key: &str) -> bool {
        let Ok(Some(sid)) = tools_core::quest_routes::story_sid(key) else {
            return false;
        };
        self.ids.contains(&sid)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        quests: &[u32],
        rows: &mut Map<String, Value>,
    ) -> (bool, Option<u32>) {
        if self.root != root || ui.button("ストーリー一覧を更新").clicked() {
            self.refresh(root);
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::YELLOW, &self.error);
            return (false, None);
        }
        if self.parts.is_empty() {
            ui.label("対象のストーリーがありません。");
            return (false, None);
        }
        let all = self
            .parts
            .iter()
            .flat_map(|part| &part.chapters)
            .flat_map(|chapter| &chapter.episodes);
        let (assigned, count) = all.fold((0usize, 0usize), |(assigned, count), episode| {
            (
                assigned + usize::from(rows.contains_key(&format!("story/{}", episode.sid))),
                count + 1,
            )
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("割当済み {assigned} / {count}話"));
            ui.checkbox(&mut self.unassigned_only, "未割当のみ表示");
        });
        let focused_sid = self.focus.take();
        if let Some(sid) = focused_sid {
            for (part, chapters) in self.parts.iter().enumerate() {
                if let Some(chapter) = chapters
                    .chapters
                    .iter()
                    .position(|chapter| chapter.episodes.iter().any(|episode| episode.sid == sid))
                {
                    self.part = part;
                    self.chapter = chapter;
                    break;
                }
            }
        }
        self.part = self.part.min(self.parts.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (index, part) in self.parts.iter().enumerate() {
                if ui
                    .selectable_value(&mut self.part, index, part_name(part.page))
                    .changed()
                {
                    self.chapter = 0;
                }
            }
        });
        let chapters = &self.parts[self.part].chapters;
        self.chapter = self.chapter.min(chapters.len().saturating_sub(1));
        let mut changed = false;
        let mut open = None;
        ui.columns(2, |columns| {
            columns[0].strong("章一覧");
            egui::ScrollArea::vertical()
                .id_salt("story-chapters")
                .max_height(300.0)
                .show_rows(&mut columns[0], 26.0, chapters.len(), |ui, range| {
                    for index in range {
                        let chapter = &chapters[index];
                        if crate::list_ui::navigation_row(
                            ui,
                            &chapter.title,
                            self.chapter == index,
                            &chapter.title,
                        )
                        .clicked()
                        {
                            self.chapter = index;
                        }
                    }
                });
            let Some(chapter) = chapters.get(self.chapter) else {
                return;
            };
            columns[1].strong(&chapter.title);
            egui::ScrollArea::vertical()
                .id_salt(("story-episodes", &self.chapter))
                .max_height(320.0)
                .show(&mut columns[1], |ui| {
                    for episode in &chapter.episodes {
                        let sid = episode.sid;
                        let key = format!("story/{sid}");
                        if self.unassigned_only && rows.contains_key(&key) {
                            continue;
                        }
                        let exists = quests.contains(&sid);
                        let row = ui.push_id(sid, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!(
                                    "第{}話 {} (SID {sid})",
                                    episode.number, episode.title
                                ));
                                if let Some(id) = rows.get(&key) {
                                    ui.label(format!("Quest {id}"));
                                    if ui.button("解除").clicked() {
                                        rows.shift_remove(&key);
                                        changed = true;
                                    }
                                } else {
                                    ui.label("未割当");
                                    if !exists {
                                        ui.label("Quest未作成");
                                    }
                                    if ui
                                        .add_enabled(
                                            exists,
                                            egui::Button::new(format!("Quest {sid} を割当")),
                                        )
                                        .clicked()
                                    {
                                        rows.insert(key, json!(sid));
                                        changed = true;
                                    }
                                }
                                if ui
                                    .add_enabled(exists, egui::Button::new("Questを編集"))
                                    .clicked()
                                {
                                    open = Some(sid);
                                }
                            })
                        });
                        if focused_sid == Some(sid) {
                            row.response.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
        });
        (changed, open)
    }
}

fn part_name(page: StoryPage) -> String {
    format!("{} 第{}部", page.kind, page.part)
}

#[derive(Default)]
pub(crate) struct QuestStoryLink {
    identity: Option<(PathBuf, u32)>,
    catalogue_root: PathBuf,
    parts: Vec<other_documents::StoryPart>,
    route: Option<Document>,
    episode_label: Option<String>,
    error: String,
}

impl QuestStoryLink {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        quest: &Document,
        status: &mut String,
    ) -> Option<u32> {
        let sid = tools_core::quest_index::parse_file_name(quest.file.strip_prefix("out/quest/")?)?;
        story_coordinate(sid)?;
        let identity = (quest.root().to_owned(), sid);
        let refresh = ui.button("ストーリー割当を再取得").clicked();
        if self.identity.as_ref() != Some(&identity) || refresh {
            self.identity = Some(identity);
            self.error.clear();
            self.route = None;
            self.episode_label = None;
            if self.catalogue_root != quest.root() || refresh || self.parts.is_empty() {
                match other_documents::story_catalogue(quest.root()) {
                    Ok(parts) => {
                        self.catalogue_root = quest.root().to_owned();
                        self.parts = parts;
                    }
                    Err(error) => {
                        self.parts.clear();
                        self.error = error;
                    }
                }
            }
            if self.error.is_empty() {
                for part in &self.parts {
                    for chapter in &part.chapters {
                        if let Some(episode) =
                            chapter.episodes.iter().find(|episode| episode.sid == sid)
                        {
                            self.episode_label = Some(format!(
                                "{} › {} › 第{}話 {}",
                                part_name(part.page),
                                chapter.title,
                                episode.number,
                                episode.title
                            ));
                        }
                    }
                }
                match Document::open_or_new_fixed(quest.root(), Editor::QuestRoutes, "") {
                    Ok(route) => self.route = Some(route),
                    Err(error) => self.error = error,
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::YELLOW, &self.error);
            return None;
        }
        let Some(episode_label) = &self.episode_label else {
            ui.label("対応するストーリーの話がありません。");
            return None;
        };
        let route = self.route.as_mut()?;
        let mut value = match tools_core::quest_routes::parse(route.text.as_bytes()) {
            Ok(value) => value,
            Err(error) => {
                *status = error;
                return None;
            }
        };
        let key = format!("story/{sid}");
        let assigned = value.get(&key).is_some();
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} ({})",
                episode_label,
                if assigned {
                    "割当済み"
                } else {
                    "未割当"
                }
            ));
            let saved_quest = quest.root().join(&quest.file).is_file();
            if ui
                .add_enabled(
                    saved_quest,
                    egui::Button::new(if assigned {
                        "割当解除"
                    } else {
                        "この話を割当"
                    }),
                )
                .clicked()
            {
                if let Some(rows) = value.as_object_mut() {
                    if assigned {
                        rows.shift_remove(&key);
                    } else {
                        rows.insert(key, json!(sid));
                    }
                }
                let previous = route.text.clone();
                match serde_json::to_string(&value)
                    .map_err(|error| error.to_string())
                    .and_then(|text| {
                        route.text = text;
                        route.save(&tools_desktop::backup_stamp()?)
                    }) {
                    Ok(()) => *status = "ストーリーの割当を保存しました。".into(),
                    Err(error) => {
                        route.text = previous;
                        *status = error;
                    }
                }
            }
            if ui.button("ストーリー側で開く").clicked() {
                open = Some(sid);
            }
        });
        open
    }
}
