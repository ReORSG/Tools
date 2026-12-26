use crate::{canonical, Result, MAX_SAFE_COUNT};
use serde_json::{json, Map, Value};

pub fn editor_percent(raw: &str) -> Result<Value> {
    // probability = displayed percentage / 100, preserving exact decimal input.
    let decimal = crate::decimal::Decimal::parse(raw.trim())?.shift(-2)?;
    decimal.probability()?;
    Ok(Value::Number(decimal.number()?))
}

pub fn editor_drop_tsv(text: &str) -> Result<Value> {
    let mut drops = Map::new();
    let lines = text.trim().lines();
    if !(1..=1000).contains(&lines.clone().count()) {
        return Err("Drop TSV must contain 1 to 1000 rows".into());
    }
    for (index, line) in lines.enumerate() {
        let mut columns = line.split('\t').map(str::trim);
        let (Some(id), Some(probability), Some(count), None) = (
            columns.next(),
            columns.next(),
            columns.next(),
            columns.next(),
        ) else {
            return Err(format!("TSV line {}: expected three fields", index + 1));
        };
        let id = canonical(id, 1, u32::MAX as u64)?.to_string();
        let probability = editor_percent(probability)?;
        let count = canonical(count, 1, MAX_SAFE_COUNT)?;
        if drops
            .insert(id, json!({"probability":probability,"count":count}))
            .is_some()
        {
            return Err(format!("TSV line {}: duplicate Item ID", index + 1));
        }
    }
    Ok(Value::Object(drops))
}
