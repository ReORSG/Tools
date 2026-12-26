//! Editing and validation only. No draw/account implementation.
use crate::{character, csv, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;
pub const RARITIES: [&str; 4] = ["R", "SR", "SSR", "UR"];
pub const NORMAL_WEIGHTS: [u32; 4] = [81, 13, 4, 2];
pub const RARE_TENTH_WEIGHTS: [u32; 4] = [0, 88, 8, 4];
pub const MAX_MASTER_ROWS: usize = 150_000;
pub const MAX_TABLE_BYTES: usize = 6 * 1024 * 1024;
pub fn master_ids(raw: &[u8]) -> Result<BTreeSet<u32>> {
    let rows = csv::records(
        &csv::decode(raw, true, csv::MAX_BYTES)?,
        &character::COLUMNS,
        csv::MAX_BYTES,
        MAX_MASTER_ROWS,
        true,
    )?;
    let mut ids = BTreeSet::new();
    let mut eligible = BTreeSet::new();
    for row in rows {
        // Original gacha reference loader allows signs and checks all fields for integer syntax.
        for (i, s) in row.iter().enumerate() {
            let t = s.trim();
            let digits = t
                .strip_prefix('+')
                .or_else(|| t.strip_prefix('-'))
                .unwrap_or(t);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("{}: 整数が必要です", character::COLUMNS[i]));
            }
        }
        let mut nums = vec![];
        for (column, (s, max)) in row[..7]
            .iter()
            .zip([
                character::MAX_ID,
                3,
                99,
                u32::MAX,
                u16::MAX as u32,
                u16::MAX as u32,
                character::MAX_SPEED,
            ])
            .enumerate()
        {
            let n = s.trim().parse::<i64>().map_err(|_| "整数範囲不正")?;
            if n < 0 || n > max as i64 {
                return Err(format!(
                    "Character Master CSVの{}: 整数範囲不正。期待0～{max}、実際{n}",
                    character::COLUMNS[column]
                ));
            }
            nums.push(n as u32);
        }
        character::character_id(nums[0], Some(nums[2]))?;
        if !ids.insert(nums[0]) {
            return Err("CharacterID重複".into());
        }
        if nums[2] != 0 {
            eligible.insert(nums[0]);
        }
    }
    if ids.is_empty() {
        return Err("Character Masterは空です".into());
    }
    Ok(eligible)
}
pub fn validate_table(table: &Value, valid_ids: &BTreeSet<u32>) -> Result<Value> {
    let object = table
        .as_object()
        .filter(|o| o.len() == RARITIES.len())
        .ok_or("R/SR/SSR/URの4キーが必要です")?;
    let mut used = BTreeSet::new();
    for rarity in &RARITIES {
        let list = object
            .get(*rarity)
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("{rarity}に1件以上必要です"))?;
        for v in list {
            let id = v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("CharacterID整数不正")?;
            character::character_id(id, None)?;
            if !used.insert(id) {
                return Err(format!(
                    "CharacterID {id}が同一テーブル内で重複しています。"
                ));
            }
            if !valid_ids.contains(&id) {
                return Err(format!("CharacterID {id}: ガチャ排出対象として存在しません（Master行なし、またはBP=0）"));
            }
        }
    }
    let mut result = editor_summary(table)?;
    result["valid"] = json!(true);
    result["total"] = json!(used.len());
    Ok(result)
}

pub fn editor_summary(table: &Value) -> Result<Value> {
    let mut summary = serde_json::Map::new();
    let mut normal = serde_json::Map::new();
    let mut tenth = serde_json::Map::new();
    for (index, rarity) in RARITIES.iter().enumerate() {
        let count = table[*rarity]
            .as_array()
            .ok_or("Invalid rarity list")?
            .len();
        // Probability per candidate = rarity allocation / number of candidates.
        let percent = |weight: u32| (count > 0).then(|| weight as f64 / count as f64);
        summary.insert((*rarity).into(), json!({"count":count,"normal_percent_per_character":percent(NORMAL_WEIGHTS[index]),"rare_tenth_percent_per_character":percent(RARE_TENTH_WEIGHTS[index])}));
        normal.insert((*rarity).into(), json!(NORMAL_WEIGHTS[index]));
        tenth.insert((*rarity).into(), json!(RARE_TENTH_WEIGHTS[index]));
    }
    Ok(json!({"rarities":summary,"normal_weights":normal,"rare_tenth_weights":tenth}))
}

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

pub fn encode_table(table: &Value, valid_ids: &BTreeSet<u32>) -> Result<Value> {
    let summary = validate_table(table, valid_ids)?;
    let ordered: serde_json::Map<String, Value> = RARITIES
        .iter()
        .map(|rarity| ((*rarity).to_owned(), table[*rarity].clone()))
        .collect();
    let content = serde_json::to_string(&ordered).map_err(|error| error.to_string())?;
    if content.len() > MAX_TABLE_BYTES {
        return Err("ガチャテーブルが保存サイズ上限を超えています。".into());
    }
    Ok(json!({"content":content,"summary":summary}))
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
