use super::{Document, Editor};
use crate::{parse_scene, scene_catalog, scene_graph};
use tools_platform::write;

impl Document {
    pub fn save(&mut self, stamp: &str) -> Result<(), String> {
        self.save_to(stamp, None)
    }

    pub fn relocate_scene(&mut self, folder: &str, name: &str, stamp: &str) -> Result<(), String> {
        if self.editor != Editor::Scene {
            return Err("Scene専用の操作です。".into());
        }
        let destination = scene_catalog::destination(folder, name)?;
        let mut value = tools_core::json::parse(self.text.as_bytes(), write::MAX_WRITE)?;
        value["scene"] =
            serde_json::json!(scene_catalog::name(&destination).ok_or("Invalid Scene name")?);
        let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
        let previous = std::mem::replace(&mut self.text, text);
        let previous_file = self.file.clone();
        let previous_hash = self.hash.clone();
        match self.save_to(stamp, Some(destination)) {
            Ok(()) => {
                self.history = Default::default();
                Ok(())
            }
            Err(error) => {
                if self.file == previous_file && self.hash == previous_hash {
                    self.text = previous;
                }
                Err(error)
            }
        }
    }

    fn save_to(&mut self, stamp: &str, requested: Option<String>) -> Result<(), String> {
        if !self.writable() {
            return Err("Read-only source file".into());
        }
        let _scene_lock = if self.editor == Editor::Scene {
            Some(write::lock_scene_catalogue(&self.root).map_err(|e| e.to_string())?)
        } else {
            None
        };
        if self.editor == Editor::Scene {
            write::recover_scene_rename(&self.root).map_err(|error| error.to_string())?;
        }
        let content = self.encoded()?;
        let editor_text = if self.editor == Editor::Scene {
            let rewritten = scene_graph::rewrite_own_references(&self.text, &self.file)?;
            let value = tools_core::json::parse(rewritten.as_bytes(), write::MAX_WRITE)?;
            serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
        } else {
            content.clone()
        };
        let destination = if self.editor == Editor::Scene {
            let scene = parse_scene(content.as_bytes(), None)?;
            let (folder, name) = scene.scene.rsplit_once('/').unwrap_or(("", &scene.scene));
            requested.unwrap_or(scene_catalog::destination(folder, name)?)
        } else {
            self.file.clone()
        };
        let previous_draft = if self.supports_draft() {
            Some(self.draft_path()?)
        } else {
            None
        };
        let relocated = destination != self.file;
        let result = if relocated && let Some(expected) = self.hash.as_deref() {
            let rewrites = scene_graph::rename_references(&self.root, &self.file, &destination)?;
            write::rename_scene(
                &self.root,
                &self.file,
                &destination,
                content.as_bytes(),
                expected,
                stamp,
                &rewrites,
            )
        } else {
            write::atomic_write(
                &self.root,
                &destination,
                content.as_bytes(),
                write::WritePolicy::Authored {
                    expected: self.hash.as_deref(),
                    overwrite: self.hash.is_some(),
                },
            )
        }
        .map_err(|e| e.to_string())?;
        self.file = destination;
        self.hash = Some(
            result["sha256"]
                .as_str()
                .ok_or("Missing saved revision")?
                .into(),
        );
        self.original = editor_text.clone();
        self.text = editor_text;
        if self.editor == Editor::Scene {
            scene_graph::after_save(&self.root, &self.file, content.as_bytes(), relocated)
                .map_err(|error| {
                    format!("Sceneは保存されましたが、参照グラフの更新に失敗しました: {error}")
                })?;
        }
        if let Some(path) = previous_draft {
            write::remove_recovery(&self.root, &path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
