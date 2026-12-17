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
    }
    if ids.is_empty() {
        return Err("Character Masterは空です".into());
    }
    Ok(ids)
}
pub fn validate_table(table: &Value, valid_ids: &BTreeSet<u32>) -> Result<Value> {
    let object = table
        .as_object()
        .filter(|o| o.len() == RARITIES.len())
        .ok_or("R/SR/SSR/URの4キーが必要です")?;
    let mut used = BTreeSet::new();
    let mut summary = serde_json::Map::new();
    let mut normal = serde_json::Map::new();
    let mut tenth = serde_json::Map::new();
    for (idx, rarity) in RARITIES.iter().enumerate() {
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
                return Err(format!(
                    "CharacterID {id}は選択したCharacter Master CSVに存在しません。"
                ));
            }
        }
        summary.insert((*rarity).into(),json!({"count":list.len(),"normal_percent_per_character":NORMAL_WEIGHTS[idx] as f64/list.len() as f64,"rare_tenth_percent_per_character":RARE_TENTH_WEIGHTS[idx] as f64/list.len() as f64}));
        normal.insert((*rarity).into(), json!(NORMAL_WEIGHTS[idx]));
        tenth.insert((*rarity).into(), json!(RARE_TENTH_WEIGHTS[idx]));
    }
    Ok(
        json!({"valid":true,"total":used.len(),"rarities":summary,"normal_weights":normal,"rare_tenth_weights":tenth}),
    )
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
