mod catalog;
mod drafts;
mod editor;
mod encoding;
mod history;
pub mod master;
mod opening;
pub mod other_documents;
pub mod quest_generation;
mod saving;
mod timestamp;

pub use editor::Editor;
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
    undo: Vec<String>,
    redo: Vec<String>,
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
            && let Some(file) = scene_catalog::catalogue(root, None)?.remove("quest/quest_select")
        {
            return Ok(Some((
                file.clone(),
                read::hash_at(root, &file).map_err(|e| e.to_string())?,
            )));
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
