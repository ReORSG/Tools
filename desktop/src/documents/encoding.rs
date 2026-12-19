use super::formats::{gacha, motion};
use super::{Document, Editor, master, quest_routes};
use crate::{parse_scene, scene_graph};
use std::path::Path;
impl Editor {
    fn encode(self, root: &Path, file: &str, text: &str) -> Result<String, String> {
        match self {
            Self::Scene => {
                let scene = parse_scene(text.as_bytes(), None)?;
                crate::scene::validate(root, &scene, file)?;
                crate::scene::encode_scene(root, text)
            }
            Self::Quest => {
                tools_core::quest::serialize(&tools_core::quest::parse(text.as_bytes())?)
            }
            Self::Formation => tools_core::formation::normalize(text, true, true),
            _ => master::encode(root, self, text),
        }
    }
}

impl Document {
    pub(super) fn encoded(&self) -> Result<String, String> {
        match self.editor {
            Editor::Gacha => gacha::gacha_encode(&self.root, &self.text, self.reference.as_ref()),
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
}
