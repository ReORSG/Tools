use super::contract::{ensure_probability, id};
use super::waves::{enemies, sorted_waves};
use crate::{canonical, Result, MAX_SAFE_COUNT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DropChange {
    pub wave: String,
    pub placement: String,
    pub enemy_id: u32,
    pub item_id: String,
    pub action: String,
    pub old_percent: String,
}

#[derive(Serialize)]
pub struct DropPlan {
    pub changes: Vec<DropChange>,
    pub probability: serde_json::Number,
    pub count: u64,
}

pub fn plan_drop_rates(
    doc: &Value,
    scope: &str,
    current_wave: &str,
    item_text: &str,
    percent_text: &str,
    add_missing: bool,
    count_text: &str,
) -> Result<DropPlan> {
    let percent = crate::decimal::Decimal::parse(
        percent_text
            .trim()
            .strip_suffix('%')
            .unwrap_or(percent_text.trim())
            .trim(),
    )?;
    let decimal = percent.shift(-2)?;
    decimal.probability()?;
    let probability = decimal.number()?;
    let count = if add_missing {
        crate::unsigned(count_text.trim(), 1, MAX_SAFE_COUNT)?
    } else {
        1
    };
    let item = if item_text.trim().is_empty() {
        None
    } else {
        Some(crate::unsigned(item_text.trim(), 1, u32::MAX as u64)?.to_string())
    };
    if add_missing && item.is_none() {
        return Err("追加時はItemIDを指定してください".into());
    }
    let waves = match scope {
        "wave" if doc.get(current_wave).is_some() => vec![current_wave.to_owned()],
        "quest" => sorted_waves(doc),
        _ => return Err("Waveまたは適用範囲不正".into()),
    };
    let mut changes = Vec::new();
    for w in waves {
        for (place, e) in enemies(&doc[&w]) {
            let Some(enemy_id) = id(&e["id"]) else {
                continue;
            };
            let drops = e["drop"].as_object().ok_or("Drop形式不正")?;
            let keys = if let Some(k) = &item {
                vec![k.clone()]
            } else {
                let mut pairs = vec![];
                for k in drops.keys() {
                    pairs.push((canonical(k, 1, u32::MAX as u64)?, k.clone()));
                }
                pairs.sort();
                pairs.into_iter().map(|(_, k)| k).collect()
            };
            for k in keys {
                let (action, old_percent) = if let Some(v) = drops.get(&k) {
                    let old = crate::decimal::Decimal::from_value(&v["probability"])?;
                    old.probability()?;
                    if old == decimal {
                        continue;
                    }
                    ("変更", old.shift(2)?.plain()?)
                } else if add_missing {
                    ("追加", "－".into())
                } else {
                    continue;
                };
                changes.push(DropChange {
                    wave: w.clone(),
                    placement: place.clone(),
                    enemy_id,
                    item_id: k,
                    action: action.into(),
                    old_percent,
                });
            }
        }
    }
    Ok(DropPlan {
        changes,
        probability,
        count,
    })
}

/// Apply atomically to a clone, checking current IDs and addition/change preconditions.
pub fn apply_drop_rates(doc: &Value, plan: &DropPlan) -> Result<Value> {
    ensure_probability(&Value::Number(plan.probability.clone()))?;
    if !(1..=MAX_SAFE_COUNT).contains(&plan.count) {
        return Err("Drop個数不正".into());
    }
    let mut out = doc.clone();
    for c in &plan.changes {
        canonical(&c.item_id, 1, u32::MAX as u64)?;
        let p = out
            .get_mut(&c.wave)
            .and_then(|w| w.get_mut("placement"))
            .ok_or("Wave参照不正")?;
        let e = match p["mode"].as_str() {
            Some("fixed") => p.get_mut("slots").and_then(|s| s.get_mut(&c.placement)),
            Some("auto") => {
                let idx = canonical(&c.placement, 0, usize::MAX as u64)? as usize;
                p.get_mut("candidates").and_then(|s| s.get_mut(idx))
            }
            _ => None,
        }
        .ok_or("配置参照不正")?;
        if id(&e["id"]) != Some(c.enemy_id) {
            return Err("Drop計画後に敵が変更されています".into());
        }
        let d = e
            .get_mut("drop")
            .and_then(Value::as_object_mut)
            .ok_or("Drop形式不正")?;
        match c.action.as_str() {
            "追加" if !d.contains_key(&c.item_id) => {
                d.insert(
                    c.item_id.clone(),
                    json!({"probability":plan.probability,"count":plan.count}),
                );
            }
            "変更" => {
                let row = d
                    .get_mut(&c.item_id)
                    .and_then(Value::as_object_mut)
                    .ok_or("Drop計画が古くなっています")?;
                let old = row.get("probability").ok_or("旧確率なし")?;
                if crate::decimal::Decimal::from_value(old)?
                    .shift(2)?
                    .plain()?
                    != c.old_percent
                {
                    return Err("Drop計画後に確率が変更されています".into());
                }
                row.insert(
                    "probability".into(),
                    Value::Number(plan.probability.clone()),
                );
            }
            _ => return Err("Drop一括変更操作不正".into()),
        }
    }
    Ok(out)
}
