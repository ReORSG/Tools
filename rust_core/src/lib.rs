//! Offline authoring logic. No SceneLogic, filesystem or GUI dependencies.
#![forbid(unsafe_code)]
pub mod dispatch;
pub mod formation;
pub mod gacha;
use master_data::master_codes;
pub mod resource;

pub type Result<T> = std::result::Result<T, String>;

pub const MAX_SAFE_COUNT: u64 = (1 << 53) - 1;

pub(crate) fn unsigned(s: &str, min: u64, max: u64) -> Result<u64> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err(format!("半角数字の整数が必要です: {s:?}"));
    }
    let n = s
        .parse::<u64>()
        .map_err(|_| "整数が範囲外です".to_string())?;
    if !(min..=max).contains(&n) {
        return Err(format!("整数は{min}～{max}の範囲です: {n}"));
    }
    Ok(n)
}
pub(crate) fn canonical(s: &str, min: u64, max: u64) -> Result<u64> {
    if s.len() > 1 && s.starts_with('0') {
        return Err("先頭ゼロのない整数が必要です".into());
    }
    unsigned(s, min, max)
}
pub mod public_data;

mod editor;
pub use editor::atlas::hit_frame;
pub use editor::search::SearchQuery;
pub use editor::{
    drafts, editor_camera, editor_resize, editor_snap, editor_transform, tool_catalog,
};

mod master_data;
pub use master_data::{character, description, effect_dictionary, masters, tactics};

mod quests;
pub use quests::{quest, quest_index, quest_presets, quest_random, quest_routes};

mod animation;
pub use animation::{motion, motion_edit};

mod formats;
pub use formats::{csv, decimal, json};
pub use game_logic::forbidden_words;
