use super::{Document, Editor, backup_stamp};
use tools_platform::{path, read, write};

impl Document {
    fn draft_tool(&self) -> Option<&'static str> {
        match self.editor {
            Editor::Scene => Some("scene"),
            Editor::Quest => Some("quest"),
            Editor::Motion => Some("motion"),
            Editor::Formation => Some("formation"),
            _ => None,
        }
    }
    pub fn supports_draft(&self) -> bool {
        self.draft_tool().is_some()
    }
    pub(super) fn draft_path(&self) -> Result<String, String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        Ok(format!(
            "out/{}",
            tools_core::drafts::name(tool, &self.file)?
        ))
    }
    pub fn save_draft(&self) -> Result<(), String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        let value = if self.editor == Editor::Formation {
            serde_json::json!({"formations":tools_core::formation::editor_import_draft(&self.text)?})
        } else if self.editor == Editor::Scene {
            crate::encode_wire_scene(
                &self.root,
                tools_core::json::parse(self.text.as_bytes(), tools_core::drafts::MAX_BYTES)?,
            )?
        } else {
            tools_core::json::parse(self.text.as_bytes(), tools_core::drafts::MAX_BYTES)?
        };
        let stamp = backup_stamp()?;
        let timestamp = format!(
            "{}-{}-{}T{}:{}:{}+00:00",
            &stamp[0..4],
            &stamp[4..6],
            &stamp[6..8],
            &stamp[9..11],
            &stamp[11..13],
            &stamp[13..15]
        );
        let plan =
            tools_core::drafts::create(tool, &self.file, &value, self.hash.as_deref(), &timestamp)?;
        let bytes = plan["content"]
            .as_str()
            .ok_or("Missing draft content")?
            .as_bytes();
        write::atomic_write(
            &self.root,
            &self.draft_path()?,
            bytes,
            write::WritePolicy::Recovery,
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    fn read_current_draft(&self) -> Result<serde_json::Value, String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        let bytes = read::read_at(
            &self.root,
            &self.draft_path()?,
            tools_core::drafts::MAX_BYTES,
        )
        .map_err(|e| e.to_string())?;
        let value = tools_core::drafts::load(&bytes, tool, &self.file)?;
        if value["source_sha256"].as_str() != self.hash.as_deref() {
            return Err("Draft source changed; reload and verify the original file".into());
        }
        Ok(value)
    }

    pub fn clear_reverted_formation(&self) -> Result<(), String> {
        if self.editor == Editor::Formation && !self.dirty() && self.has_draft()? {
            self.read_current_draft()?;
            self.discard_draft()?;
        }
        Ok(())
    }

    pub fn restore_draft(&mut self) -> Result<(), String> {
        let value = self.read_current_draft()?;
        let text = if self.editor == Editor::Formation {
            let rows = serde_json::from_value(value["data"]["formations"].clone())
                .map_err(|e| e.to_string())?;
            let text = tools_core::formation::editor_csv(rows, true)?;
            tools_core::formation::editor_import_draft(&text)?;
            text
        } else if self.editor == Editor::Scene {
            let resolved = crate::resolve_wire_scene(&self.root, value["data"].clone())?;
            serde_json::to_string_pretty(&resolved).map_err(|error| error.to_string())?
        } else {
            serde_json::to_string_pretty(&value["data"]).map_err(|e| e.to_string())?
        };
        let previous = std::mem::replace(&mut self.text, text);
        self.remember(previous);
        Ok(())
    }
    pub fn has_draft(&self) -> Result<bool, String> {
        Ok(path::resolve(&self.root, &self.draft_path()?, false)
            .map_err(|error| error.to_string())?
            .is_file())
    }
    pub fn discard_draft(&self) -> Result<(), String> {
        write::remove_recovery(&self.root, &self.draft_path()?).map_err(|e| e.to_string())
    }
}
