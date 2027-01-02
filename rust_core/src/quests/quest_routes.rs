//! Quest-specific editor adapter for SceneLogic S24. No Scene graph traversal,
//! button identity resolution, or generic Action registry is implemented here.
mod coordinates;
mod dictionary;
mod editor;
mod story;

pub use coordinates::{classify, classify_batch, hall_label, story_coordinate, StoryCoordinate};
pub use dictionary::{check_quest_ids, encode, import_rows, mapping, parse, story_sid};
pub(crate) use editor::{editor_import_additions, editor_route_row, editor_route_status};
pub use story::{parse_story_page, StoryChapter, StoryEpisode, StoryPage, STORY_PAGES};

const MAX_ROWS: usize = 50_000;
