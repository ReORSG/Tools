use super::super::{
    contract::{ensure_probability, id, integer, positive_count},
    waves::{enemies, sorted_waves},
};
use super::finding::{finding, Finding};
use crate::{canonical, Result, MAX_SAFE_COUNT};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn validate_rewards(v: &Value, out: &mut Vec<Finding>) {
    let Some(rows) = v.as_array() else {
        finding(out, "QUEST_CLEAR_REWARDS", "/clear_rewards", "必須配列です");
        return;
    };
    for (i, row) in rows.iter().enumerate() {
        let p = format!("/clear_rewards/{i}");
        if !row
            .as_object()
            .is_some_and(|o| o.len() == 2 && o.contains_key("item_id") && o.contains_key("count"))
        {
            finding(
                out,
                "QUEST_CLEAR_REWARD_KEYS",
                &p,
                "item_idとcountのみ必要です",
            );
            continue;
        }
        if integer(&row["item_id"], 1, u32::MAX as u64).is_none() {
            finding(
                out,
                "QUEST_CLEAR_REWARD_ITEM",
                format!("{p}/item_id"),
                "ItemID不正",
            );
        }
        if positive_count(&row["count"]).is_none() {
            finding(
                out,
                "QUEST_CLEAR_REWARD_COUNT",
                format!("{p}/count"),
                "個数不正",
            );
        }
    }
}

/// Static upper bound; gold counted by primary enemy; each item has global max-drop * 4.
pub fn reward_capacity(doc: &Value) -> Result<BTreeMap<u32, u128>> {
    let mut totals: BTreeMap<u32, u128> = BTreeMap::new();
    let ap = integer(&doc["ap_cost"], 0, u32::MAX as u64).ok_or("消費AP不正")?;
    // 共通候補の数量は聖王石1、Gold = AP × 100、騎士ポイント = AP × 10。
    let mut max_drop = BTreeMap::from([(1, 1)]);
    if ap > 0 {
        max_drop.extend([(2, ap * 100), (3, ap * 10)]);
    }
    let rows = doc["clear_rewards"]
        .as_array()
        .ok_or("clear_rewards形式不正")?;
    for r in rows {
        let id = integer(&r["item_id"], 1, u32::MAX as u64).ok_or("ItemID不正")? as u32;
        *totals.entry(id).or_default() +=
            positive_count(&r["count"]).ok_or("報酬個数不正")? as u128;
    }
    for w in sorted_waves(doc) {
        let wave = &doc[&w];
        let p = &wave["placement"];
        let mut gold = Vec::new();
        for (_, e) in enemies(wave) {
            let eid = id(&e["id"]).ok_or("EnemyID不正")?;
            gold.push(id(&doc["enemy_status"][eid.to_string()]["gold"]).ok_or("Gold不正")? as u128);
            let drops = e["drop"].as_object().ok_or("Drop形式不正")?;
            for (k, d) in drops {
                let id = canonical(k, 1, u32::MAX as u64)? as u32;
                let c = positive_count(&d["count"]).ok_or("Drop個数不正")?;
                if ensure_probability(&d["probability"])? > 0.0 {
                    let n = max_drop.entry(id).or_default();
                    *n = (*n).max(c);
                }
            }
        }
        let amount = match p["mode"].as_str() {
            Some("fixed") => gold.iter().sum(),
            Some("auto") => {
                gold.into_iter().max().unwrap_or(0)
                    * integer(&p["max_count"], 1, 9).ok_or("max_count不正")? as u128
            }
            _ => return Err("placement mode不正".into()),
        };
        *totals.entry(2).or_default() += amount;
    }
    for (i, c) in max_drop {
        *totals.entry(i).or_default() += 4 * c as u128;
    }
    for (i, c) in &totals {
        if *c > MAX_SAFE_COUNT as u128 {
            return Err(format!(
                "Item ID {i}: 報酬上界 {c} が最大値 {MAX_SAFE_COUNT} を超えています"
            ));
        }
    }
    Ok(totals)
}
