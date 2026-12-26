use super::RARITIES;
use crate::Result;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub fn editor_add(
    table: &Value,
    rarity: &str,
    values: &[String],
    allowed: &BTreeSet<u32>,
) -> Result<Value> {
    add_candidates(table, rarity, values.iter().map(String::as_str), allowed)
}

pub(crate) fn editor_add_text(
    table: &Value,
    rarity: &str,
    text: &str,
    allowed: &BTreeSet<u32>,
) -> Result<Value> {
    let values = text
        .split(|c| {
            crate::editor::browser_text::is_whitespace(c) || matches!(c, ',' | '、' | '，' | ';')
        })
        .filter(|value| !value.is_empty());
    add_candidates(table, rarity, values, allowed)
}

fn add_candidates<'a>(
    table: &Value,
    rarity: &str,
    values: impl Iterator<Item = &'a str>,
    allowed: &BTreeSet<u32>,
) -> Result<Value> {
    let mut values = values.peekable();
    if !RARITIES.contains(&rarity) || values.peek().is_none() {
        return Err("Select candidates and a rarity".into());
    }
    let mut seen = BTreeSet::new();
    for key in RARITIES {
        let list = table[key].as_array().ok_or("Invalid rarity list")?;
        seen.extend(list.iter().filter_map(|v| v.as_u64()));
    }
    let mut added = Vec::new();
    for value in values {
        let id = crate::canonical(value, 0, u32::MAX as u64 - 1)?;
        if !allowed.contains(&(id as u32)) {
            return Err(format!(
                "CharacterID {id}: ガチャ排出対象外（Master行なし、またはBP=0）"
            ));
        }
        if !seen.insert(id) {
            return Err(format!("CharacterID {id}: duplicate candidate"));
        }
        added.push(json!(id));
    }
    let mut result = table.clone();
    result[rarity]
        .as_array_mut()
        .ok_or("Invalid rarity list")?
        .extend(added);
    Ok(result)
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CandidateAction {
    Up,
    Down,
    Remove,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CandidateChange {
    Remove(usize),
    Swap(usize, usize),
}
impl CandidateAction {
    pub(crate) fn plan(self, len: usize, index: usize) -> Option<CandidateChange> {
        if index >= len {
            return None;
        }
        match self {
            Self::Remove => Some(CandidateChange::Remove(index)),
            Self::Up if index > 0 => Some(CandidateChange::Swap(index, index - 1)),
            Self::Down if index + 1 < len => Some(CandidateChange::Swap(index, index + 1)),
            _ => None,
        }
    }
    pub fn apply<T>(self, rows: &mut Vec<T>, index: usize) -> bool {
        match self.plan(rows.len(), index) {
            Some(CandidateChange::Remove(i)) => {
                rows.remove(i);
            }
            Some(CandidateChange::Swap(i, j)) => rows.swap(i, j),
            None => return false,
        }
        true
    }
}
