mod enemy_filter;
pub(crate) mod quest_catalog;
pub(crate) mod quest_generator_view;
pub(crate) mod quest_routes;
pub(crate) mod quest_story_link;
pub(crate) mod quest_view;
mod story_routes;

const BOSS_LABELS: [&str; 4] = [
    "通常 (0)",
    "通常表示・ボス枠 (1)",
    "人型ボス (2)",
    "大型ボス (3)",
];
