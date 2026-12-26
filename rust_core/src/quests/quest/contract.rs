use crate::{canonical, json as strict_json, Result, MAX_SAFE_COUNT};
use serde_json::{json, Value};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;

pub const MAX_WAVE_DIGITS: usize = 18;

pub const MAX_STATUS: usize = 10_000;

pub const BOARD_ROWS: [[u8; 3]; 3] = [[9, 8, 7], [6, 5, 4], [3, 2, 1]];

pub const SPEED_LABELS: [&str; 33] = [
    "SS9", "SS8", "SS7", "SS6", "SS5", "SS4", "SS3", "SS2", "SS1", "SS+", "SS", "SS-", "S+", "S",
    "S-", "A+", "A", "A-", "B+", "B", "B-", "C+", "C", "C-", "D+", "D", "D-", "E+", "E", "E-",
    "F+", "F", "F-",
];

pub(super) const STATUS_FIELDS: [&str; 10] = [
    "attribute",
    "hp",
    "attack",
    "defense",
    "speed",
    "skill1",
    "skill2",
    "gold",
    "objecttype",
    "animationeffect",
];

pub(super) fn integer(v: &Value, min: u64, max: u64) -> Option<u64> {
    v.as_u64().filter(|n| (min..=max).contains(n))
}

pub(super) fn id(v: &Value) -> Option<u32> {
    integer(v, 0, u32::MAX as u64).map(|n| n as u32)
}

pub(super) fn positive_count(v: &Value) -> Option<u64> {
    integer(v, 1, MAX_SAFE_COUNT)
}

pub fn parse(raw: &[u8]) -> Result<Value> {
    strict_json::parse(raw, MAX_BYTES)
}

pub fn speed_entries() -> Value {
    Value::Array(
        SPEED_LABELS
            .iter()
            .enumerate()
            .map(|(n, s)| json!({"label":s,"value":n}))
            .collect(),
    )
}

pub fn ensure_probability(value: &Value) -> Result<f64> {
    crate::decimal::Decimal::from_value(value)?.probability()
}

pub fn public_skill_id(v: &Value) -> Result<u32> {
    if let Some(s) = v.as_str() {
        return Ok(canonical(s, 0, (u32::MAX - 1) as u64)? as u32);
    }
    integer(v, 0, (u32::MAX - 1) as u64)
        .map(|n| n as u32)
        .ok_or("SkillID不正".into())
}
