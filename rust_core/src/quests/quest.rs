//! Quest authoring validation; no placement RNG or battle execution.

mod contract;
mod draft;
mod drops;
mod editor;
mod encoding;
mod experience;
mod references;
mod validation;
mod waves;

pub use contract::{
    BOARD_ROWS, MAX_BYTES, MAX_STATUS, MAX_WAVE_DIGITS, SPEED_LABELS, ensure_probability, parse,
    public_skill_id, speed_entries,
};
pub use draft::{editor_json_check, editor_open, integer_fields, invalid_reward_counts};
pub use drops::{DropChange, DropPlan, apply_drop_rates, plan_drop_rates};
pub(crate) use editor::{
    duplicate_skills, editor_wave_view, metadata_placements, metadata_values, status_edit,
};
pub use editor::{
    editor_drop_tsv, editor_missing_status_fields, editor_percent, editor_status_references,
    editor_status_value, editor_wave_change, editor_wave_keys,
};
pub use encoding::serialize;
pub use experience::{automatic_clear_exp, difficulty};
pub use references::{ReferenceFinding, references};
pub use validation::{Finding, reward_capacity, validate};
pub use waves::{
    empty_quest, empty_wave, occupied_slots, reindex_waves, reorder_wave_keys, sorted_waves,
    wave_enemies, wave_mode,
};
pub const DEFAULT_AP_COST: u32 = 10;
