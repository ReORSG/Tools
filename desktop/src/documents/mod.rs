mod catalog;
mod drafts;
mod editor;
mod encoding;
mod formats;
mod history;
mod opening;
pub mod quest_generation;
mod saving;
mod timestamp;

pub use editor::Editor;
pub use formats::master;
pub(crate) use formats::quest_routes;

// Keep the published import paths for consumers of the desktop library.
pub mod other_documents {
    pub use super::formats::gacha::{gacha_encode, master_ids};
    pub use super::formats::motion::{import_asset, motion_encode, motion_relative};
    pub use super::formats::quest_routes::{ROUTE_SCENE, ROUTES, route_candidates, route_encode};
    pub use super::formats::story_catalog::{StoryPart, catalogue as story_catalogue, story_ids};
}

pub use timestamp::backup_stamp;

use crate::scene_catalog;
use std::path::{Path, PathBuf};
use tools_platform::read;

pub struct Document {
    pub editor: Editor,
    pub file: String,
    pub text: String,
    original: String,
    hash: Option<String>,
    pub reference: Option<(String, String)>,
    history: history::History,
    root: PathBuf,
}

impl Document {
    pub fn writable(&self) -> bool {
        master::name(self.editor)
            .is_none_or(|kind| tools_core::tool_catalog::writable_master_path(kind, &self.file))
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn dirty(&self) -> bool {
        self.hash.is_none() || self.text != self.original
    }

    fn initial_reference(root: &Path, editor: Editor) -> Result<Option<(String, String)>, String> {
        if editor == Editor::QuestRoutes
            && let Some(file) =
                scene_catalog::catalogue(root, None)?.remove(quest_routes::ROUTE_SCENE_ID)
        {
            let hash = read::hash_at(root, &file).map_err(|e| e.to_string())?;
            return Ok(Some((file, hash)));
        }
        Ok(None)
    }
    pub fn set_master(&mut self, file: &str) -> Result<(), String> {
        if self.editor != Editor::Gacha || !Editor::Character.accepts(file) {
            return Err("Invalid Character Master reference".into());
        }
        let hash = read::hash_at(&self.root, file).map_err(|e| e.to_string())?;
        self.reference = Some((file.into(), hash));
        Ok(())
    }
}
