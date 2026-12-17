use crate::{canonical, csv, Result};
use std::collections::{BTreeMap, BTreeSet};

pub const HEADERS: [&str; 13] = [
    "ID",
    "Name",
    "Description",
    "GridID1",
    "Effect",
    "GridID2",
    "Effect",
    "GridID3",
    "Effect",
    "GridID4",
    "Effect",
    "GridID5",
    "Effect",
];
pub const MAX_ROWS: usize = 100_000;
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
const KINDS: [&str; 5] = ["ATK", "DEF", "SPD", "SKILLRATE", "SKILLPOWER"];

pub fn normalize_effect(effect: &str) -> Result<String> {
    if effect == "NONE" {
        return Ok(effect.to_owned());
    }
    let parts: Vec<_> = effect.split('_').collect();
    if parts.len() != 3
        || !["BATTLE", "CB", "BOTH"].contains(&parts[0])
        || !["ALL", "SLASH", "PIERCE", "STRIKE", "RANGED"].contains(&parts[1])
    {
        return Err("Effect対象・属性コードが不正です".into());
    }
    let mut found = BTreeMap::new();
    for token in parts[2].split('|') {
        let (kind, tail) = KINDS
            .iter()
            .find_map(|k| token.strip_prefix(*k).map(|tail| (*k, tail)))
            .ok_or("Effect補正コード不正")?;
        let mag = tail
            .strip_prefix("UP")
            .or_else(|| tail.strip_prefix("DOWN"))
            .ok_or("Effect方向不正")?;
        let n = canonical(mag, 0, 10)?;
        if found.insert(kind, (n, token)).is_some() {
            return Err("Effect補正種類の重複".into());
        }
    }
    let tokens: Vec<_> = KINDS
        .iter()
        .filter_map(|k| found.get(k).filter(|(n, _)| *n != 0).map(|(_, t)| *t))
        .collect();
    Ok(if tokens.is_empty() {
        "NONE".into()
    } else {
        format!("{}_{}_{}", parts[0], parts[1], tokens.join("|"))
    })
}

pub fn normalize(text: &str, protect_formulas: bool, sequential: bool) -> Result<String> {
    let mut rows = csv::records(text, &HEADERS, MAX_BYTES, MAX_ROWS, false)?;
    if rows.is_empty() {
        return Err("編成データが1件以上必要です".into());
    }
    let mut ids = BTreeSet::new();
    for (idx, row) in rows.iter_mut().enumerate() {
        let id = canonical(&row[0], 0, u32::MAX as u64)?;
        if !ids.insert(id) || (sequential && id != idx as u64 + 1) {
            return Err(format!("{}行目: ID重複または連番不正", idx + 2));
        }
        for (i, max) in [(1, 20), (2, 256)] {
            let value = &mut row[i];
            if protect_formulas
                && value
                    .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
                    .starts_with(['=', '+', '-', '@'])
            {
                value.insert(0, '\'');
            }
            let len = value.encode_utf16().count();
            if len > max || (i == 1 && len == 0) {
                return Err(format!(
                    "{}行目の{}: 長さは{}～{max}文字（UTF-16単位）が必要です。実際: {len}文字",
                    idx + 2,
                    HEADERS[i],
                    usize::from(i == 1)
                ));
            }
        }
        let mut pairs = Vec::new();
        let mut previous = 0;
        for p in (3..13).step_by(2) {
            let (slot, effect) = (&row[p], &row[p + 1]);
            if slot.is_empty() && effect.is_empty() {
                continue;
            }
            let n = canonical(slot, 1, 9)?;
            if n <= previous {
                return Err("GridIDは重複のない昇順が必要です".into());
            }
            previous = n;
            pairs.push(slot.clone());
            pairs.push(normalize_effect(effect)?);
        }
        if pairs.is_empty() {
            return Err("1～5マスが必要です".into());
        }
        pairs.resize(10, String::new());
        row[3..].clone_from_slice(&pairs);
    }
    csv::encode(&HEADERS, &rows, true, true, MAX_BYTES)
}
