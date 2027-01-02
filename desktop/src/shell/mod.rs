mod appearance;
mod catalog;
mod document_panel;
#[cfg(test)]
mod editor_tests;
mod files_panel;
mod frame;
mod home_panel;
mod menu;
mod navigation;
mod notice_history;
mod scene_files;
mod session;
mod shortcut_windows;
mod startup;
mod workspace;

use crate::asset_views::atlas_view;
use crate::editors::{effects_view, formation_view, master_view};
use crate::publishing::{dictionary_view, publication_view};
use crate::quests::{quest_catalog, quest_generator_view, quest_view};
use crate::widgets::json_editor;
use crate::{editors, list_ui, motion, quests, scene_view};
use catalog::{editor_description, editor_title};
use eframe::egui;
pub(super) use startup::run;
use std::path::PathBuf;
use tools_desktop::{Document, Editor};

struct App {
    root: Option<PathBuf>,
    startup_dictionary: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    editor: Editor,
    files: Vec<String>,
    file_matches: files_panel::FileMatches,
    before_edit: String,
    document: Option<Document>,
    status: String,
    notices: notice_history::NoticeHistory,
    home: bool,
    home_query: String,
    navigation_visible: bool,
    files_visible: bool,
    preferences: serde_json::Value,
    reveal_file: bool,
    waves: quest_view::WaveEditor,
    quest_catalog: quest_catalog::QuestCatalog,
    generator: quest_generator_view::Generator,
    formations: formation_view::FormationEditor,
    master: master_view::MasterEditor,
    effects: effects_view::EffectsEditor,
    scene: scene_view::SceneEditor,
    scene_files: scene_files::SceneFiles,
    gacha: editors::gacha::GachaEditor,
    routes: quests::quest_routes::RouteEditor,
    quest_story: quests::quest_story_link::QuestStoryLink,
    motion: motion::MotionEditor,
    dictionary: dictionary_view::DictionaryView,
    forbidden_words: editors::forbidden_words_view::View,
    atlas: atlas_view::AtlasView,
    publication: publication_view::PublicationPanel,
    draft_due: Option<(String, std::time::Instant)>,
    new_name: String,
    shortcut_help: bool,
    tool_search: bool,
    tool_query: String,
    file_list: list_ui::ListState,
    tool_list: list_ui::ListState,
    focus_tool_search: bool,
    file_search: String,
    focus_file_search: bool,
    focus_home_search: bool,
    publication_open: bool,
    generator_open: bool,
    quest_catalog_open: bool,
    source_open: bool,
    scene_source_text: String,
    effects_open: bool,
}

impl App {
    fn new() -> Self {
        Self {
            root: None,
            startup_dictionary: None,
            editor: Editor::Quest,
            files: vec![],
            file_matches: Default::default(),
            before_edit: String::new(),
            document: None,
            status: String::new(),
            notices: Default::default(),
            home: false,
            home_query: String::new(),
            navigation_visible: true,
            files_visible: true,
            preferences: serde_json::json!({"version":1,"tool":"home","files":{}}),
            reveal_file: false,
            waves: Default::default(),
            quest_catalog: Default::default(),
            generator: Default::default(),
            formations: Default::default(),
            master: Default::default(),
            effects: Default::default(),
            scene: Default::default(),
            scene_files: Default::default(),
            gacha: Default::default(),
            routes: Default::default(),
            quest_story: Default::default(),
            motion: Default::default(),
            dictionary: Default::default(),
            forbidden_words: Default::default(),
            atlas: Default::default(),
            publication: Default::default(),
            draft_due: None,
            new_name: String::new(),
            shortcut_help: false,
            tool_search: false,
            tool_query: String::new(),
            file_list: Default::default(),
            tool_list: Default::default(),
            focus_tool_search: false,
            file_search: String::new(),
            focus_file_search: false,
            focus_home_search: false,
            publication_open: false,
            generator_open: false,
            quest_catalog_open: false,
            source_open: false,
            scene_source_text: String::new(),
            effects_open: false,
        }
    }
}
