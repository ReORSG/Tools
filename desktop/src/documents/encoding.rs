use super::formats::{gacha, motion};
use super::{Document, Editor, master, quest_routes};
use crate::{parse_resolved_scene, scene_graph};
use std::path::Path;
impl Editor {
    fn encode(self, root: &Path, file: &str, text: &str) -> Result<String, String> {
        match self {
            Self::Scene => {
                let scene = parse_resolved_scene(text.as_bytes(), None)?;
                crate::scene::validate(root, &scene, file)?;
                crate::scene::encode_scene(root, text)
            }
            Self::Quest => {
                tools_core::quest::serialize(&tools_core::quest::parse(text.as_bytes())?)
            }
            Self::Formation => tools_core::formation::normalize_named(text, true, true),
            _ => master::encode(root, self, text),
        }
    }
}

impl Document {
    pub(super) fn encoded(&self) -> Result<String, String> {
        match self.editor {
            Editor::Gacha => {
                let id = tools_core::gacha::table_id(&self.file)
                    .ok_or("ガチャファイル名が不正です。")?;
                let table = tools_core::json::parse(
                    self.text.as_bytes(),
                    tools_core::gacha::MAX_TABLE_BYTES,
                )?;
                tools_core::gacha::validate_schedule(&table, id)?;
                gacha::gacha_encode(&self.root, &self.text, self.reference.as_ref())
            }
            Editor::QuestRoutes => {
                quest_routes::route_encode(&self.root, &self.text, self.reference.as_ref())
            }
            Editor::Motion => motion::motion_encode(&self.root, &self.text),
            Editor::Scene => self.editor.encode(
                &self.root,
                &self.file,
                &scene_graph::rewrite_own_references(&self.text, &self.file)?,
            ),
            _ => self.editor.encode(&self.root, &self.file, &self.text),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.encoded().map(|_| ())
    }

    pub fn scene_wire_text(&self) -> Result<String, String> {
        let value =
            tools_core::json::parse(self.text.as_bytes(), tools_platform::write::MAX_WRITE)?;
        let wire = crate::encode_wire_scene(&self.root, value)?;
        serde_json::to_string_pretty(&wire).map_err(|error| error.to_string())
    }

    pub fn replace_scene_wire_text(&mut self, text: &str) -> Result<(), String> {
        let value = tools_core::json::parse(text.as_bytes(), tools_platform::write::MAX_WRITE)?;
        scene_logic::document::SceneDocument::from_value(value.clone(), None)?;
        let resolved = crate::resolve_wire_scene(&self.root, value)?;
        self.text = serde_json::to_string_pretty(&resolved).map_err(|error| error.to_string())?;
        Ok(())
    }
}
