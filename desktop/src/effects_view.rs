use eframe::egui;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tools_core::{effect_dictionary, masters};
use tools_desktop::{Document, master};
use tools_platform::{path, read, write};

const FILE: &str = "out/config/master_effect_dictionary.json";

#[derive(Default)]
pub struct EffectsEditor {
    root: PathBuf,
    kind: Option<masters::Kind>,
    expected: Value,
    rules: Value,
    original: Value,
    loaded: bool,
}
impl EffectsEditor {
    pub fn dirty(&self) -> bool {
        self.loaded && self.original != self.rules
    }
    fn raw(root: &Path) -> Result<Option<Vec<u8>>, String> {
        let file = path::resolve(root, FILE, false).map_err(|e| e.to_string())?;
        if file.exists() {
            read::read_at(root, FILE, 1024 * 1024)
                .map(Some)
                .map_err(|e| e.to_string())
        } else {
            Ok(None)
        }
    }
    fn load(&mut self, doc: &Document, kind: masters::Kind) -> Result<(), String> {
        let raw = Self::raw(doc.root())?;
        let data = effect_dictionary::load(raw.as_deref())?;
        self.rules = data["rules"][master::name(doc.editor).ok_or("Invalid Master")?].clone();
        self.original = self.rules.clone();
        self.expected = data["sha256"].clone();
        self.root = doc.root().to_owned();
        self.kind = Some(kind);
        self.loaded = true;
        Ok(())
    }
    fn save(&mut self, doc: &Document, kind: masters::Kind) -> Result<(), String> {
        let raw = Self::raw(doc.root())?;
        let rules: Vec<effect_dictionary::Rule> =
            serde_json::from_value(self.rules.clone()).map_err(|e| e.to_string())?;
        let plan = effect_dictionary::change(raw.as_deref(), kind, &rules, &self.expected)?;
        let content = plan["content"]
            .as_str()
            .ok_or("Missing effect dictionary output")?;
        write::atomic_write(
            doc.root(),
            FILE,
            content.as_bytes(),
            write::WritePolicy::Authored {
                expected: self.expected.as_str(),
                overwrite: self.expected.is_string(),
            },
        )
        .map_err(|e| e.to_string())?;
        self.load(doc, kind)
    }
    pub fn save_pending(&mut self, doc: &Document) -> Result<(), String> {
        if !self.dirty() {
            return Ok(());
        }
        let kind = self.kind.ok_or("効果辞書の種別が未設定です")?;
        if self.root != doc.root() || master::kind(doc.editor) != Some(kind) {
            return Err("効果辞書の編集対象が一致しません".into());
        }
        self.save(doc, kind)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, doc: &Document, status: &mut String) {
        let Some(kind) =
            master::kind(doc.editor).filter(|kind| *kind != masters::Kind::OfflineItem)
        else {
            return;
        };
        egui::CollapsingHeader::new("効果辞書を編集")
            .default_open(true)
            .show(ui, |ui| {
                if (!self.loaded || self.kind != Some(kind) || self.root != doc.root())
                    && let Err(error) = self.load(doc, kind)
                {
                    *status = error;
                    return;
                }
                crate::json_editor::show(ui, &mut self.rules, ui.id().with("effect-dictionary"));
                if ui
                    .add_enabled(self.dirty(), egui::Button::new("効果辞書を保存"))
                    .clicked()
                {
                    *status = self
                        .save(doc, kind)
                        .map(|_| "効果辞書を保存しました".into())
                        .unwrap_or_else(|e| e);
                }
            });
    }
}
