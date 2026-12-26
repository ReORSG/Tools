use super::MAX_MASTER_ROWS;
use crate::{character, csv, Result};
use std::collections::BTreeSet;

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
