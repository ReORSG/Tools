//! Editing and validation only. No draw/account implementation.
use crate::{character, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;
mod editor;
mod master_reference;

pub(crate) use editor::editor_add_text;
pub use editor::{editor_add, CandidateAction};
pub use master_reference::master_ids;

pub const RARITIES: [&str; 4] = ["R", "SR", "SSR", "UR"];
pub const NORMAL_WEIGHTS: [u32; 4] = [81, 13, 4, 2];
pub const RARE_TENTH_WEIGHTS: [u32; 4] = [0, 88, 8, 4];
pub const MAX_MASTER_ROWS: usize = 150_000;
pub const MAX_TABLE_BYTES: usize = 6 * 1024 * 1024;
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
