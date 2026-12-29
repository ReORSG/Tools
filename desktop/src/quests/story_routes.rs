use super::quest_routes::{QuestAction, quest_button};
use eframe::egui;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};
use tools_core::quest_routes::StoryPage;
use tools_desktop::other_documents;

#[derive(Default)]
pub(super) struct StoryEditor {
    root: PathBuf,
    catalogue: StoryCatalogue,
    keys: Vec<String>,
    error: String,
    part: usize,
    chapter: usize,
    focus: Option<u32>,
    unassigned_only: bool,
}

impl StoryEditor {
    pub(super) fn refresh(&mut self, root: &Path) {
        self.root = root.to_owned();
        match StoryCatalogue::load(root) {
            Ok(catalogue) => {
                self.keys = catalogue
                    .locations
                    .keys()
                    .map(|sid| format!("story/{sid}"))
                    .collect();
                self.catalogue = catalogue;
                self.error.clear();
            }
            Err(error) => {
                self.keys.clear();
                self.catalogue = Default::default();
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
        self.catalogue.locations.contains_key(&sid)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        quests: &HashSet<u32>,
        rows: &mut Map<String, Value>,
    ) -> (bool, Option<QuestAction>) {
        if self.root != root || ui.button("ストーリー一覧を更新").clicked() {
            self.refresh(root);
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::YELLOW, &self.error);
            return (false, None);
        }
        if self.catalogue.parts.is_empty() {
            ui.label("対象のストーリーがありません。");
            return (false, None);
        }
        let assigned = self
            .keys
            .iter()
            .filter(|key| rows.contains_key(*key))
            .count();
        let count = self.catalogue.locations.len();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("割当済み {assigned} / {count}節"));
            ui.checkbox(&mut self.unassigned_only, "未割当のみ表示");
        });
        let focused_sid = self.focus.take();
        if let Some((part, chapter, _)) =
            focused_sid.and_then(|sid| self.catalogue.locations.get(&sid).copied())
        {
            self.part = part;
            self.chapter = chapter;
        }
        self.part = self.part.min(self.catalogue.parts.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (index, part) in self.catalogue.parts.iter().enumerate() {
                if ui
                    .selectable_value(&mut self.part, index, part_name(part.page))
                    .changed()
                {
                    self.chapter = 0;
                }
            }
        });
        self.show_chapters(ui, quests, rows, focused_sid)
    }

    fn show_chapters(
        &mut self,
        ui: &mut egui::Ui,
        quests: &HashSet<u32>,
        rows: &mut Map<String, Value>,
        focused_sid: Option<u32>,
    ) -> (bool, Option<QuestAction>) {
        let chapters = &self.catalogue.parts[self.part].chapters;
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
                    for (episode, &sid) in chapter
                        .episodes
                        .iter()
                        .flat_map(|episode| episode.sections.iter().map(move |sid| (episode, sid)))
                    {
                        let key = format!("story/{sid}");
                        if self.unassigned_only && rows.contains_key(&key) {
                            continue;
                        }
                        let exists = quests.contains(&sid);
                        let target = rows
                            .get(&key)
                            .and_then(Value::as_u64)
                            .and_then(|id| u32::try_from(id).ok())
                            .unwrap_or(sid);
                        let row = ui.push_id(sid, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!(
                                    "第{}話・第{}節 {} (SID {sid})",
                                    episode.number,
                                    sid % 100,
                                    episode.title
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
                                if let Some(action) = quest_button(ui, quests, target) {
                                    open = Some(action);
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
pub(super) struct StoryCatalogue {
    parts: Vec<other_documents::StoryPart>,
    locations: BTreeMap<u32, (usize, usize, usize)>,
}

impl StoryCatalogue {
    pub(super) fn load(root: &Path) -> Result<Self, String> {
        let parts = other_documents::story_catalogue(root)?;
        let mut locations = BTreeMap::new();
        for (part_index, part) in parts.iter().enumerate() {
            for (chapter_index, chapter) in part.chapters.iter().enumerate() {
                for (episode_index, episode) in chapter.episodes.iter().enumerate() {
                    for &sid in &episode.sections {
                        locations.insert(sid, (part_index, chapter_index, episode_index));
                    }
                }
            }
        }
        Ok(Self { parts, locations })
    }

    pub(super) fn episode_label(&self, sid: u32) -> Option<String> {
        let &(part, chapter, episode) = self.locations.get(&sid)?;
        let part = &self.parts[part];
        let chapter = &part.chapters[chapter];
        let episode = &chapter.episodes[episode];
        Some(format!(
            "{} › {} › 第{}話 {} › 第{}節",
            part_name(part.page),
            chapter.title,
            episode.number,
            episode.title,
            sid % 100
        ))
    }
}
