use super::story_routes::StoryCatalogue;
use eframe::egui;
use serde_json::json;
use std::path::PathBuf;
use tools_core::quest_routes::story_coordinate;
use tools_desktop::{Document, Editor};
#[derive(Default)]
pub(crate) struct QuestStoryLink {
    identity: Option<(PathBuf, u32)>,
    catalogue_root: PathBuf,
    catalogue: Option<StoryCatalogue>,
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
            self.error = self.reload(quest, sid, refresh).err().unwrap_or_default();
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

    fn reload(&mut self, quest: &Document, sid: u32, refresh: bool) -> Result<(), String> {
        self.route = None;
        self.episode_label = None;
        if self.catalogue_root != quest.root() || refresh || self.catalogue.is_none() {
            self.catalogue = None;
            self.catalogue = Some(StoryCatalogue::load(quest.root())?);
            self.catalogue_root = quest.root().to_owned();
        }
        self.episode_label = self
            .catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.episode_label(sid));
        self.route = Some(Document::open_or_new_fixed(
            quest.root(),
            Editor::QuestRoutes,
            "",
        )?);
        Ok(())
    }
}
