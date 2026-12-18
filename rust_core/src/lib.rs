//! Offline authoring logic. No SceneLogic, filesystem or GUI dependencies.
#![forbid(unsafe_code)]
pub mod character;
pub mod csv;
pub mod dispatch;
pub mod editor_camera;
pub mod editor_snap;
pub mod editor_transform;
pub mod effect_dictionary;
pub mod formation;
pub mod gacha;
pub mod json;
mod master_codes;
pub mod masters;
pub mod motion;
pub mod quest;
pub mod quest_index;
pub mod quest_random;
pub mod resource;
pub mod tactics;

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
pub mod decimal;
pub mod description;
pub mod drafts;
pub mod motion_edit;
pub mod public_data;
pub mod quest_presets;
pub mod quest_routes;
pub mod tool_catalog;
