use super::{App, Editor, workspace};

impl App {
    pub(super) fn change_editor(&mut self, editor: Editor) {
        if !self.home && editor == self.editor || !self.allow_leave() {
            return;
        }
        self.remember_workspace();
        self.home = false;
        self.editor = editor;
        self.reset_tool();
        self.refresh();
        self.open_preferred_document();
        self.files_visible =
            !(self.document.is_some() && tools_desktop::master::name(editor).is_some());
    }

    fn reset_tool(&mut self) {
        self.effects = Default::default();
        self.draft_due = None;
        self.document = None;
        self.gacha = Default::default();
        self.forbidden_words = Default::default();
        self.quest_story.reset();
        self.scene.stop_audio();
        self.file_search.clear();
        self.before_edit = String::new();
        self.focus_file_search = false;
        self.file_list = Default::default();
        self.source_open = false;
        self.effects_open = false;
        self.generator_open = false;
        self.quest_catalog_open = false;
        self.new_name.clear();
        self.reveal_file = false;
    }

    pub(super) fn go_home(&mut self) {
        if !self.home && self.allow_leave() {
            self.remember_workspace();
            self.reset_tool();
            self.home = true;
            self.home_query.clear();
        }
    }

    pub(super) fn restore_workspace(&mut self) {
        if let Some(root) = &self.root {
            match workspace::preferences(root) {
                Ok(value) => self.preferences = value,
                Err(error) => {
                    self.status = format!("作業画面の設定を読み込めませんでした。{error}")
                }
            }
        }
        self.home = true;
        let editor = Editor::ALL
            .into_iter()
            .find(|editor| self.preferences["tool"] == editor.label());
        let folder = self.preferences["scene_folder"]
            .as_str()
            .unwrap_or_default();
        if tools_desktop::scene_catalog::destination(folder, "sample").is_ok() {
            self.scene_files.folder = Some(folder.into());
        }
        let files_visible = self.preferences["file_panel"].as_bool().unwrap_or(true);
        self.navigation_visible = self.preferences["navigation"].as_bool().unwrap_or(true);
        if let Some(editor) = editor {
            self.home = false;
            self.editor = editor;
            self.refresh();
            self.open_preferred_document();
            self.files_visible =
                files_visible || self.document.is_none() && self.editor != Editor::Dictionary;
        }
    }

    pub(super) fn remember_workspace(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        let mut next = self.preferences.clone();
        next["tool"] = serde_json::json!(if self.home {
            "home"
        } else {
            self.editor.label()
        });
        next["navigation"] = serde_json::json!(self.navigation_visible);
        next["file_panel"] = serde_json::json!(self.files_visible);
        next["scene_folder"] =
            serde_json::json!(self.scene_files.folder.as_deref().unwrap_or_default());
        if let Some(document) = &self.document
            && self.files.contains(&document.file)
        {
            next["files"][document.editor.label()] = serde_json::json!(document.file);
        }
        if next != self.preferences {
            if let Err(error) = workspace::save_preferences(root, &next) {
                self.status = format!("作業画面の設定を保存できませんでした。{error}");
            }
            self.preferences = next;
        }
    }
}
