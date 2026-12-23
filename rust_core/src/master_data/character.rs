use crate::{csv, unsigned, Result};
pub use game_logic::master_source::character::HEADER as COLUMNS;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
pub const MAX_ROWS: usize = 20_000;
pub const MAX_ID: u32 = 9_929_999;
const BASE_RADIX: u32 = 10_000;
const BP_RADIX: u32 = 100_000;
pub const MAX_SPEED: u32 = 32;
pub fn character_id(id: u32, bp: Option<u32>) -> Result<(u32, u32, u32)> {
    let variant = id / BP_RADIX;
    let flag = (id % BP_RADIX) / BASE_RADIX;
    let base = id % BASE_RADIX;
    if id > MAX_ID
        || flag > 2
        || !(1000..=9999).contains(&base)
        || bp.is_some_and(|b| variant != 0 && variant != b)
    {
        return Err(format!(
            "CharacterID {id}: 有効な合成IDの整数、種別、基礎ID、BPを確認してください。"
        ));
    }
    Ok((variant, flag, base))
}
#[derive(Default)]
pub struct References<'a> {
    pub skill_ids: Option<&'a BTreeSet<u32>>,
    pub tactics_ids: Option<&'a BTreeSet<u32>>,
    pub require_skill: bool,
    pub require_tactics: bool,
}
pub fn validate_rows(rows: &Value, refs: References<'_>) -> Result<Vec<Vec<u32>>> {
    let rows = rows
        .as_array()
        .filter(|r| r.len() <= MAX_ROWS)
        .ok_or("Character CSV行数不正")?;
    let mut ids = BTreeSet::new();
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let row = row
            .as_array()
            .ok_or_else(|| format!("{}行目: 期待{}列の配列", i + 2, COLUMNS.len()))?;
        if row.len() != COLUMNS.len() {
            return Err(format!(
                "{}行目: 期待{}列、実際{}列。列順: {}",
                i + 2,
                COLUMNS.len(),
                row.len(),
                COLUMNS.join(",")
            ));
        }
        let mut values = Vec::new();
        for (j, v) in row.iter().enumerate() {
            let max = match j {
                0 => MAX_ID,
                1 => 3,
                2 => 99,
                4 | 5 | 9 | 10 => u16::MAX as u32,
                6 => MAX_SPEED,
                7 | 8 => u32::MAX - 1,
                _ => u32::MAX,
            };
            let n = if let Some(s) = v.as_str() {
                unsigned(s.trim(), 0, max as u64).map_err(|error| {
                    format!("{}行目の{}: {error}。実際: {s:?}", i + 2, COLUMNS[j])
                })?
            } else {
                v.as_u64().filter(|n| *n <= max as u64).ok_or_else(|| {
                    format!(
                        "{}行目の{}: 期待0～{max}の整数、実際 {v}",
                        i + 2,
                        COLUMNS[j]
                    )
                })?
            };
            values.push(n as u32);
        }
        character_id(values[0], Some(values[2]))?;
        if !ids.insert(values[0]) {
            return Err("CharacterID重複".into());
        }
        if values[7] != 0 && values[7] == values[8] {
            return Err("SkillとUFの非ゼロIDが重複しています".into());
        }
        if refs.require_skill && refs.skill_ids.is_none() {
            return Err(
                "保存前にout/assets/data/skill/skill_master.csvを配置してください。".into(),
            );
        }
        for (column, v) in COLUMNS[7..9].iter().zip(&values[7..9]) {
            if *v != 0 && refs.skill_ids.is_some_and(|s| !s.contains(v)) {
                return Err(format!(
                    "{}行目: {column} ID {v}はSkill Masterに存在しません。",
                    i + 2
                ));
            }
        }
        for (column, v) in COLUMNS[9..11].iter().zip(&values[9..11]) {
            if *v != 0 && refs.require_tactics && refs.tactics_ids.is_none() {
                return Err(
                    "保存前にout/assets/data/tactics/tactics_master.csvを配置してください。".into(),
                );
            }
            if *v != 0 && refs.tactics_ids.is_some_and(|s| !s.contains(v)) {
                return Err(format!(
                    "{}行目: {column} ID {v}はTactics Masterに存在しません。",
                    i + 2
                ));
            }
        }
        out.push(values);
    }
    Ok(out)
}
pub fn parse_csv(raw: &[u8]) -> Result<Vec<Vec<String>>> {
    csv::records(
        &csv::decode(raw, true, csv::MAX_BYTES)?,
        &COLUMNS,
        csv::MAX_BYTES,
        MAX_ROWS,
        true,
    )
}
pub fn encode_rows(rows: &Value, refs: References<'_>) -> Result<String> {
    let rows = validate_rows(rows, refs)?
        .into_iter()
        .map(|r| r.into_iter().map(|v| v.to_string()).collect())
        .collect::<Vec<_>>();
    csv::encode(&COLUMNS, &rows, false, false, csv::MAX_BYTES)
}

/// Browser editing view: retain invalid cells while returning valid decimal cells as JSON integers.
pub fn parse_editable(raw: &[u8]) -> Result<Value> {
    let rows = parse_csv(raw)?;
    let rows: Vec<Vec<Value>> = rows
        .into_iter()
        .map(|r| {
            r.into_iter()
                .map(|s| {
                    let s = s.trim();
                    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                        let digits = s.trim_start_matches('0');
                        let digits = if digits.is_empty() { "0" } else { digits };
                        if let Ok(n) = digits.parse::<serde_json::Number>() {
                            return Value::Number(n);
                        }
                    }
                    Value::String(s.to_owned())
                })
                .collect()
        })
        .collect();
    Ok(serde_json::json!(rows))
}
fn stat_int(v: &Value, max: u32) -> Option<u32> {
    if let Some(s) = v.as_str() {
        unsigned(s.trim(), 0, max as u64).ok().map(|n| n as u32)
    } else {
        v.as_u64()
            .filter(|x| *x <= max as u64)
            .map(|x| x as u32)
            .or_else(|| {
                v.as_f64()
                    .filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f <= max as f64)
                    .map(|f| f as u32)
            })
    }
}
/// Browser fields use ECMAScript whitespace (BOM included, NEL excluded).
fn editor_number(value: &Value) -> Option<u32> {
    match value.as_str() {
        Some(raw) => {
            let digits =
                raw.trim_matches(|c: char| c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace()));
            unsigned(digits, 0, MAX_ID.into()).ok().map(|id| id as u32)
        }
        None => stat_int(value, MAX_ID),
    }
}

pub(crate) fn editor_id(input: &Value) -> Option<(u32, u32, u32)> {
    let id = if let Some(value) = input.get("id") {
        editor_number(value)?
    } else {
        compose_id(
            editor_number(&input["variant"])?,
            editor_number(&input["flag"])?,
            editor_number(&input["base"])?,
        )
        .ok()?
    };
    character_id(id, None).ok()
}

pub fn bp_statistics(rows: &Value) -> Result<Value> {
    use serde_json::json;
    use std::collections::BTreeMap;
    let rows = rows
        .as_array()
        .filter(|a| a.len() <= MAX_ROWS)
        .ok_or("Character行数不正")?;
    let mut grouped = BTreeMap::<u32, [Vec<u32>; 4]>::new();
    let mut excluded = 0;
    for row in rows {
        let Some(a) = row.as_array().filter(|r| r.len() == COLUMNS.len()) else {
            excluded += 1;
            continue;
        };
        let Some(bp) = stat_int(&a[2], 99) else {
            excluded += 1;
            continue;
        };
        let values = [
            stat_int(&a[3], u32::MAX),
            stat_int(&a[4], u16::MAX as u32),
            stat_int(&a[5], u16::MAX as u32),
            stat_int(&a[6], MAX_SPEED),
        ];
        if values.iter().any(Option::is_none) {
            excluded += 1;
            continue;
        }
        let g = grouped.entry(bp).or_default();
        for (i, n) in values.into_iter().enumerate() {
            if let Some(n) = n {
                g[i].push(n);
            }
        }
    }
    let groups: Vec<_> = grouped
        .into_iter()
        .map(|(bp, mut lists)| {
            let count = lists[0].len();
            let fields: Vec<_> = lists
                .iter_mut()
                .map(|values| field_statistics(values))
                .collect();
            json!({"bp":bp,"count":count,"fields":fields})
        })
        .collect();
    Ok(json!({"groups":groups,"excluded":excluded,"included":rows.len()-excluded}))
}
fn field_statistics(values: &mut [u32]) -> Value {
    let count = values.len();
    let (mut sum, mut min, mut max) = (0u64, u32::MAX, 0u32);
    for &value in values.iter() {
        sum += u64::from(value);
        min = min.min(value);
        max = max.max(value);
    }
    // Mean = sum / count; median = middle value, or the mean of the two middle values.
    let (lower, middle, _) = values.select_nth_unstable(count / 2);
    let median = if count.is_multiple_of(2) {
        (f64::from(*lower.iter().max().expect("even nonempty group")) + f64::from(*middle)) / 2.0
    } else {
        f64::from(*middle)
    };
    serde_json::json!({"mean":sum as f64/count as f64,"median":median,"max":max,"min":min})
}
pub fn compose_id(variant: u32, flag: u32, base: u32) -> Result<u32> {
    if variant > 99 || flag > 2 || !(1000..=9999).contains(&base) {
        return Err("合成ID項目不正".into());
    }
    let id = variant * BP_RADIX + flag * BASE_RADIX + base;
    character_id(id, Some(variant))?;
    Ok(id)
}
pub fn apply_id(rows: &Value, index: usize, variant: u32, flag: u32, base: u32) -> Result<Value> {
    let mut rows = rows.as_array().ok_or("Character配列不正")?.clone();
    let id = compose_id(variant, flag, base)?;
    if rows
        .iter()
        .enumerate()
        .any(|(i, row)| i != index && stat_int(&row[0], MAX_ID) == Some(id))
    {
        return Err("CharacterID重複".into());
    }
    let row = rows
        .get_mut(index)
        .and_then(Value::as_array_mut)
        .filter(|r| r.len() == COLUMNS.len())
        .ok_or("編集行不正")?;
    row[0] = serde_json::json!(id);
    if variant != 0 {
        row[2] = serde_json::json!(variant);
    }
    Ok(Value::Array(rows))
}
/// The original decimal token is preserved for display and asset filenames.
pub fn chara_no(record: &Value) -> Result<String> {
    let n = if let Some(s) = record["charaNo"].as_str() {
        s.to_owned()
    } else {
        record["charaNo"]
            .as_number()
            .filter(|n| n.to_string().bytes().all(|b| b.is_ascii_digit()))
            .ok_or("charaNo不正")?
            .to_string()
    };
    if n.is_empty()
        || n.len() > 255 - "mini__r.ExportJson".len()
        || !n.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("charaNo不正".into());
    }
    Ok(n)
}

/// Collection record -> right-facing asset path. Actual asset load is SceneLogic/host.
pub fn preview_path(record: &Value) -> Result<String> {
    let n = chara_no(record)?;
    Ok(format!(
        "{}/mini_{n}_r.ExportJson",
        crate::tool_catalog::ENEMY_DIRECTORY
    ))
}
pub fn collection_groups(ids: &[u32]) -> BTreeMap<u32, Vec<u32>> {
    let mut groups = BTreeMap::<u32, Vec<u32>>::new();
    for &id in ids {
        if let Ok((_, _, base)) = character_id(id, None) {
            groups.entry(base).or_default().push(id);
        }
    }
    groups
}

fn collection_entry(record: &Value) -> Option<(&'static str, usize)> {
    let number = if let Some(value) = record["charaNo"].as_u64() {
        u32::try_from(value).ok()?
    } else {
        let value = record["charaNo"].as_str()?;
        if !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        value.parse::<u32>().ok()?
    };
    let prefix = number / 1000;
    let tail = number % 1000;
    if !(1..=4).contains(&prefix) || tail == 0 {
        return None;
    }
    Some((
        ["CUT", "STICK", "HIT", "SHOOT"][(prefix - 1) as usize],
        (tail - 1) as usize,
    ))
}

pub fn display_names(ids: &[u32], collections: &Value) -> Value {
    let mut names = serde_json::Map::new();
    for (base, ids) in collection_groups(ids) {
        let record = &collections[base.to_string()];
        let name = record["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| {
                let (key, index) = collection_entry(record)?;
                collections[key]["unitList"].as_array()?.get(index)?["charaName"]
                    .as_str()
                    .filter(|name| !name.is_empty())
            });
        if let Some(name) = name {
            for id in ids {
                names.insert(id.to_string(), Value::String(name.to_owned()));
            }
        }
    }
    Value::Object(names)
}
