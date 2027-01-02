use super::{App, Document, Editor};

impl App {
    pub(super) fn refresh(&mut self) {
        if self.editor == Editor::QuestRoutes {
            self.routes.invalidate_candidates();
        }
        self.files.clear();
        self.file_matches.valid = false;
        if let Some(root) = &self.root {
            if self.editor == Editor::Scene {
                match self.scene_files.refresh(root) {
                    Ok(files) => self.files = files,
                    Err(error) => self.status = error,
                }
                return;
            }
            if self.editor == Editor::Atlas {
                if let Err(error) = self.atlas.refresh_browser(root) {
                    self.status = error;
                }
                return;
            }
            match self.editor.files(root) {
                Ok(files) => self.files = files,
                Err(error) => self.status = error,
            }
            if self.editor == Editor::Quest
                && let Err(error) = self.quest_catalog.reload(root)
            {
                self.status = error;
            }
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.document.as_ref().is_some_and(Document::dirty)
            || self.effects.dirty()
            || self.forbidden_words.dirty()
    }

    pub(super) fn allow_leave(&mut self) -> bool {
        if let Some(document) = &self.document
            && document.editor == Editor::Formation
            && document.dirty()
        {
            return match document.save_draft() {
                Ok(()) => true,
                Err(error) => {
                    rfd::MessageDialog::new()
                        .set_title("編成の自動保存に失敗しました")
                        .set_description(&error)
                        .show();
                    false
                }
            };
        }
        if !self.dirty() {
            return true;
        }
        match rfd::MessageDialog::new()
            .set_title("未保存の変更")
            .set_description(
                "変更を保存しますか？
はい：保存して移動
いいえ：変更を破棄
キャンセル：編集を続ける",
            )
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.save_before_leaving(),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }

    fn save_before_leaving(&mut self) -> bool {
        let result = (|| -> Result<(), String> {
            if self.editor == Editor::ForbiddenWords {
                let root = self.root.as_deref().ok_or("作業フォルダーがありません。")?;
                self.forbidden_words.save(root)?;
                return Ok(());
            }
            let document = self.document.as_mut().ok_or("保存対象の文書がありません")?;
            self.effects.save_pending(document)?;
            if document.dirty() {
                document.save(&tools_desktop::backup_stamp()?)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = "保存しました".into();
                self.refresh();
                true
            }
            Err(error) => {
                self.status = error;
                false
            }
        }
    }

    pub(super) fn adopt_document(&mut self, document: Document) {
        if document.editor == Editor::Gacha {
            self.gacha = Default::default();
        }
        self.document = Some(document);
        self.effects = Default::default();
        self.source_open = false;
        self.effects_open = false;
        self.draft_due = None;
        self.status.clear();
    }

    pub(super) fn adopt_new_document(&mut self, mut document: Document) {
        if document.editor != Editor::Scene {
            self.adopt_document(document);
            return;
        }
        let saved = tools_desktop::backup_stamp().and_then(|stamp| document.save(&stamp));
        self.scene_files.folder =
            Some(tools_desktop::scene_catalog::folder(&document.file).to_owned());
        self.adopt_document(document);
        self.refresh();
        self.reveal_file = true;
        match saved {
            Ok(()) => {
                self.new_name.clear();
                self.file_search.clear();
                self.status = "シーンを作成しました。".into();
            }
            Err(error) => self.status = error,
        }
    }

    pub(super) fn open_preferred_document(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        let editor = self.editor;
        if editor == Editor::Formation {
            self.formations = Default::default();
            match Document::open_or_new_fixed(root, editor, "") {
                Ok(mut document) => {
                    match document.has_draft() {
                        Ok(true) => match document.restore_draft() {
                            Ok(()) => self.status = "編成の自動保存を復元しました。".into(),
                            Err(error) => self.status = error,
                        },
                        Ok(false) => self.status.clear(),
                        Err(error) => self.status = error,
                    }
                    self.document = Some(document);
                }
                Err(error) => self.status = error,
            }
            return;
        }
        let remembered = self.preferences["files"][editor.label()]
            .as_str()
            .filter(|path| self.files.iter().any(|file| file == path));
        let standard = tools_desktop::master::name(editor)
            .and_then(|kind| tools_core::tool_catalog::default_master_path(kind).ok());
        let preferred = remembered
            .or_else(|| {
                standard
                    .as_deref()
                    .filter(|path| self.files.iter().any(|file| file == path))
            })
            .or_else(|| {
                (tools_desktop::master::name(editor).is_some() && self.files.len() == 1)
                    .then(|| self.files[0].as_str())
            });
        let result = if let Some(file) = preferred {
            Some(Document::open(root, editor, file))
        } else {
            match editor {
                Editor::QuestRoutes => Some(Document::open_or_new_fixed(root, editor, "")),
                Editor::Gacha => Some(Document::open_or_new_fixed(root, editor, "rare")),
                Editor::Motion if self.files.is_empty() => {
                    self.new_name = "battle_motion_project".into();
                    None
                }
                Editor::Motion => self
                    .files
                    .first()
                    .map(|file| Document::open(root, editor, file)),
                _ => None,
            }
        };
        if let Some(result) = result {
            match result {
                Ok(document) => {
                    if editor == Editor::Scene {
                        self.scene_files.folder =
                            Some(tools_desktop::scene_catalog::folder(&document.file).into());
                    }
                    self.document = Some(document);
                    self.reveal_file = true;
                    self.status.clear();
                }
                Err(error) => self.status = error,
            }
        }
    }
}
