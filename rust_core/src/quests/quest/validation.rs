use super::contract::{
    ensure_probability, id, integer, positive_count, MAX_STATUS, MAX_WAVE_DIGITS, SPEED_LABELS,
    STATUS_FIELDS,
};
use super::waves::{enemies, sorted_waves, wave_digits};
use crate::{canonical, Result, MAX_SAFE_COUNT};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: &'static str,
    pub code: &'static str,
    pub path: String,
    pub message: String,
    pub wave: String,
    pub slot: String,
    pub item: String,
    pub source: &'static str,
}

fn finding(
    out: &mut Vec<Finding>,
    code: &'static str,
    path: impl Into<String>,
    message: impl Into<String>,
) {
    let path = path.into();
    let parts: Vec<_> = path.split('/').collect();
    let wave = parts
        .get(1)
        .filter(|s| s.starts_with("wave"))
        .copied()
        .unwrap_or("")
        .to_owned();
    let slot = parts
        .get(3)
        .filter(|s| matches!(**s, "slots" | "candidates"))
        .and_then(|_| parts.get(4))
        .copied()
        .unwrap_or("")
        .to_owned();
    let item = parts
        .iter()
        .position(|s| *s == "drop")
        .and_then(|i| parts.get(i + 1))
        .copied()
        .unwrap_or("")
        .to_owned();
    out.push(Finding {
        severity: "error",
        code,
        path,
        message: message.into(),
        wave,
        slot,
        item,
        source: "structure",
    });
}

fn keys(
    out: &mut Vec<Finding>,
    object: &Map<String, Value>,
    expected: &[&str],
    path: &str,
    missing: &'static str,
    unknown: &'static str,
) {
    for field in expected {
        if !object.contains_key(*field) {
            finding(
                out,
                missing,
                format!("{path}/{field}"),
                format!("必須項目がありません: {field}"),
            );
        }
    }
    for field in object.keys() {
        if !expected.contains(&field.as_str()) {
            finding(
                out,
                unknown,
                format!("{path}/{field}"),
                format!("未対応項目: {field}"),
            );
        }
    }
}

fn validate_drops(drops: &Value, path: &str, out: &mut Vec<Finding>) -> bool {
    let Some(o) = drops.as_object() else {
        finding(out, "QUEST_DROP_TYPE", path, "dropはオブジェクトです");
        return false;
    };
    let mut positive = false;
    for (k, v) in o {
        let p = format!("{path}/{k}");
        if canonical(k, 1, u32::MAX as u64).is_err() {
            finding(out, "QUEST_ITEM_KEY", &p, "Itemキー不正");
        }
        let Some(row) = v.as_object() else {
            finding(out, "QUEST_DROP_ENTRY", &p, "Drop候補はオブジェクトです");
            continue;
        };
        keys(
            out,
            row,
            &["probability", "count"],
            &p,
            "QUEST_DROP_REQUIRED",
            "QUEST_DROP_UNKNOWN",
        );
        if !v["probability"].is_number() {
            finding(
                out,
                "QUEST_PROB_TYPE",
                format!("{p}/probability"),
                "重みはJSON数値です",
            );
        } else {
            match ensure_probability(&v["probability"]) {
                Ok(n) => positive |= n > 0.0,
                Err(e) => finding(out, "QUEST_PROB_RANGE", format!("{p}/probability"), e),
            }
        }
        if positive_count(&v["count"]).is_none() {
            finding(
                out,
                "QUEST_DROP_COUNT",
                format!("{p}/count"),
                "個数が範囲外です",
            );
        }
    }
    positive
}

fn validate_enemy(v: &Value, base: &str, fixed: bool, status: &Value, out: &mut Vec<Finding>) {
    let Some(o) = v.as_object() else {
        finding(out, "QUEST_ENEMY_TYPE", base, "敵設定はオブジェクトです");
        return;
    };
    let expected: &[&str] = if fixed {
        &["id", "multi", "drop", "bosstype"]
    } else {
        &["id", "drop", "bosstype"]
    };
    keys(
        out,
        o,
        expected,
        base,
        "QUEST_REQUIRED",
        if fixed {
            "QUEST_ENEMY_UNKNOWN"
        } else {
            "QUEST_AUTO_CANDIDATE_UNKNOWN"
        },
    );
    match id(&v["id"]) {
        None => finding(
            out,
            "QUEST_ENEMY_ID",
            format!("{base}/id"),
            "EnemyID整数不正",
        ),
        Some(n) => {
            if status
                .as_object()
                .is_some_and(|s| !s.contains_key(&n.to_string()))
            {
                finding(
                    out,
                    "QUEST_STATUS_REFERENCE",
                    format!("{base}/id"),
                    format!("Enemy ID {n} の定義がありません"),
                );
            }
        }
    }
    if o.contains_key("bosstype") && integer(&v["bosstype"], 0, 3).is_none() {
        finding(
            out,
            "QUEST_BOSSTYPE",
            format!("{base}/bosstype"),
            "bosstypeは0～3です",
        );
    }
    let positive = validate_drops(&v["drop"], &format!("{base}/drop"), out);
    if v["bosstype"].as_i64().is_some_and(|n| n >= 1) && !positive {
        finding(
            out,
            "QUEST_BOSS_DROP_REQUIRED",
            format!("{base}/drop"),
            "ボスには正の重みを持つDropが必要です",
        );
    }
}

fn validate_status(status: &Value, out: &mut Vec<Finding>) {
    let Some(o) = status.as_object() else {
        finding(
            out,
            "QUEST_STATUS_REQUIRED",
            "/enemy_status",
            "enemy_statusは必須辞書です",
        );
        return;
    };
    if o.len() > MAX_STATUS {
        finding(
            out,
            "QUEST_STATUS_LIMIT",
            "/enemy_status",
            "敵ステータス上限超過",
        );
    }
    for (k, v) in o {
        let base = format!("/enemy_status/{k}");
        if canonical(k, 0, u32::MAX as u64).is_err() {
            finding(out, "QUEST_STATUS_ID", &base, "敵ステータスID不正");
        }
        let Some(row) = v.as_object() else {
            finding(
                out,
                "QUEST_STATUS_TYPE",
                &base,
                "敵ステータスはオブジェクトです",
            );
            continue;
        };
        for field in STATUS_FIELDS {
            let value = &v[field];
            let path = format!("{base}/{field}");
            if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
                finding(
                    out,
                    "QUEST_STATUS_MISSING_FIELD",
                    path,
                    format!("{field}は必須です"),
                );
                continue;
            }
            let error = match field {
                "objecttype" if integer(value, 0, 2).is_none() => Some("QUEST_OBJECTTYPE"),
                "animationeffect"
                    if value.as_i64().and_then(|x| i32::try_from(x).ok()).is_none() =>
                {
                    Some("QUEST_ANIMATIONEFFECT")
                }
                "gold" if id(value).is_none() => Some("QUEST_GOLD_VALUE"),
                "attribute" if integer(value, 0, 3).is_none() => Some("QUEST_ATTRIBUTE_VALUE"),
                "speed" if integer(value, 0, (SPEED_LABELS.len() - 1) as u64).is_none() => {
                    Some("QUEST_SPEED_VALUE")
                }
                "hp" | "attack" | "defense"
                    if !value
                        .as_f64()
                        .is_some_and(|n| n >= 0.0 && (n as f32).is_finite())
                        || crate::decimal::Decimal::from_value(value)
                            .map_or(true, |d| d.is_negative()) =>
                {
                    Some("QUEST_STATUS_NUMBER")
                }
                "skill1" | "skill2" if id(value).is_none() && !value.is_string() => {
                    Some("QUEST_STATUS_IDENTIFIER")
                }
                _ => None,
            };
            if let Some(code) = error {
                finding(out, code, path, format!("{field}の値が不正です"));
            }
        }
        if id(&v["skill1"]).is_some_and(|n| n != 0 && Some(n) == id(&v["skill2"])) {
            finding(
                out,
                "QUEST_SKILL_DUPLICATE",
                format!("{base}/skill2"),
                "Skill1とSkill2の非ゼロIDが重複しています",
            );
        }
        for field in row.keys() {
            if !STATUS_FIELDS.contains(&field.as_str()) {
                finding(
                    out,
                    "QUEST_STATUS_UNKNOWN_FIELD",
                    format!("{base}/{field}"),
                    "未対応ステータス",
                );
            }
        }
    }
}

fn validate_rewards(v: &Value, out: &mut Vec<Finding>) {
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

pub fn validate(doc: &Value) -> Vec<Finding> {
    let mut out = vec![];
    let Some(o) = doc.as_object() else {
        finding(
            &mut out,
            "QUEST_ROOT_TYPE",
            "/",
            "Questルートはオブジェクトです",
        );
        return out;
    };
    let status = &doc["enemy_status"];
    validate_status(status, &mut out);
    validate_rewards(&doc["clear_rewards"], &mut out);
    let waves = sorted_waves(doc);
    for key in o.keys() {
        if ["enemy_status", "clear_rewards"].contains(&key.as_str()) {
            continue;
        }
        match wave_digits(key) {
            None => finding(
                &mut out,
                "QUEST_UNKNOWN_ROOT",
                format!("/{key}"),
                "未対応ルートキー",
            ),
            Some(s) if s.len() > MAX_WAVE_DIGITS => finding(
                &mut out,
                "QUEST_WAVE_INDEX_TOOL_LIMIT",
                format!("/{key}"),
                "Wave番号上限超過",
            ),
            _ => {}
        }
    }
    if o.is_empty() {
        finding(&mut out, "QUEST_EMPTY", "/", "Waveが1つ以上必要です");
    }
    if !o.contains_key("wave1") {
        finding(&mut out, "QUEST_WAVE1_MISSING", "/wave1", "wave1が必要です");
    }
    if waves
        .iter()
        .enumerate()
        .any(|(i, w)| *w != format!("wave{}", i + 1))
    {
        finding(&mut out, "QUEST_WAVE_GAP", "/", "Wave番号は欠番なしです");
    }
    for w in &waves {
        let wave = &doc[w];
        let path = format!("/{w}");
        let Some(wo) = wave.as_object() else {
            finding(&mut out, "QUEST_WAVE_TYPE", &path, "Waveはオブジェクトです");
            continue;
        };
        keys(
            &mut out,
            wo,
            &["placement"],
            &path,
            "QUEST_REQUIRED",
            "QUEST_WAVE_UNKNOWN",
        );
        let p = &wave["placement"];
        let base = format!("{path}/placement");
        let Some(po) = p.as_object() else {
            finding(
                &mut out,
                "QUEST_PLACEMENT_TYPE",
                &base,
                "placementはオブジェクトです",
            );
            continue;
        };
        match p["mode"].as_str() {
            Some("fixed") => {
                keys(
                    &mut out,
                    po,
                    &["mode", "slots"],
                    &base,
                    "QUEST_REQUIRED",
                    "QUEST_PLACEMENT_UNKNOWN",
                );
                let Some(slots) = p["slots"].as_object() else {
                    finding(
                        &mut out,
                        "QUEST_SLOTS_TYPE",
                        format!("{base}/slots"),
                        "slotsはオブジェクトです",
                    );
                    continue;
                };
                if !(1..=9).contains(&slots.len()) {
                    finding(
                        &mut out,
                        "QUEST_ENEMY_COUNT",
                        format!("{base}/slots"),
                        "固定Waveは1～9体です",
                    );
                }
                let mut occupied = BTreeSet::new();
                for (slot, e) in slots {
                    let ep = format!("{base}/slots/{slot}");
                    let Ok(primary) = canonical(slot, 1, 9) else {
                        finding(&mut out, "QUEST_SLOT_KEY", &ep, "基本配置は1～9です");
                        continue;
                    };
                    validate_enemy(e, &ep, true, status, &mut out);
                    if !e.is_object() {
                        continue;
                    }
                    let mut own = BTreeSet::from([primary]);
                    if let Some(multi) = e["multi"].as_array() {
                        if multi.len() > 8 {
                            finding(
                                &mut out,
                                "QUEST_MULTI_COUNT",
                                format!("{ep}/multi"),
                                "multiは最大8マスです",
                            );
                        }
                        for (i, v) in multi.iter().enumerate() {
                            match integer(v, 1, 9) {
                                None => finding(
                                    &mut out,
                                    "QUEST_MULTI_VALUE",
                                    format!("{ep}/multi/{i}"),
                                    "追加占有は1～9です",
                                ),
                                Some(n) if !own.insert(n) => finding(
                                    &mut out,
                                    "QUEST_MULTI_DUPLICATE",
                                    format!("{ep}/multi/{i}"),
                                    "追加占有の重複",
                                ),
                                _ => {}
                            }
                        }
                    } else {
                        finding(
                            &mut out,
                            "QUEST_MULTI_TYPE",
                            format!("{ep}/multi"),
                            "multiは配列です",
                        );
                    }
                    for n in own {
                        if !occupied.insert(n) {
                            finding(
                                &mut out,
                                "QUEST_SLOT_OCCUPIED",
                                format!("{ep}/multi"),
                                format!("配置{n}が競合します"),
                            );
                        }
                    }
                }
            }
            Some("auto") => {
                keys(
                    &mut out,
                    po,
                    &["mode", "min_count", "max_count", "candidates"],
                    &base,
                    "QUEST_REQUIRED",
                    "QUEST_PLACEMENT_UNKNOWN",
                );
                if !matches!((integer(&p["min_count"],1,9),integer(&p["max_count"],1,9)),(Some(a),Some(b))if a<=b)
                {
                    finding(
                        &mut out,
                        "QUEST_AUTO_COUNT_RANGE",
                        &base,
                        "1 <= min_count <= max_count <= 9 が必要",
                    );
                }
                if let Some(c) = p["candidates"].as_array().filter(|c| !c.is_empty()) {
                    for (i, e) in c.iter().enumerate() {
                        validate_enemy(
                            e,
                            &format!("{base}/candidates/{i}"),
                            false,
                            status,
                            &mut out,
                        );
                    }
                } else {
                    finding(
                        &mut out,
                        "QUEST_AUTO_CANDIDATES",
                        format!("{base}/candidates"),
                        "空でない候補配列が必要",
                    );
                }
            }
            _ => finding(
                &mut out,
                "QUEST_PLACEMENT_MODE",
                format!("{base}/mode"),
                "fixedまたはautoが必要",
            ),
        }
    }
    if out.is_empty() {
        for w in &waves {
            let p = &doc[w]["placement"];
            let bosses = enemies(&doc[w])
                .into_iter()
                .filter(|(_, enemy)| enemy["bosstype"].as_u64().is_some_and(|kind| kind > 0))
                .count();
            if (p["mode"] == "fixed" && bosses > 1)
                || (p["mode"] == "auto" && bosses > 0 && p["max_count"].as_u64().unwrap_or(0) > 1)
            {
                finding(
                    &mut out,
                    "QUEST_BOSS_COUNT",
                    format!("/{w}/placement"),
                    "Boss count must be at most one per Wave",
                );
            }
            let chests = enemies(&doc[w])
                .into_iter()
                .filter(|(_, e)| {
                    id(&e["id"]).is_some_and(|n| {
                        matches!(status[n.to_string()]["objecttype"].as_u64(), Some(1 | 2))
                    })
                })
                .count();
            if p["mode"] == "fixed" && chests > 1
                || p["mode"] == "auto" && chests > 0 && p["max_count"].as_u64().unwrap_or(0) > 1
            {
                finding(
                    &mut out,
                    "QUEST_CHEST_COUNT",
                    format!("/{w}/placement"),
                    "宝箱の配置数が上限を超えています",
                );
            }
        }
    }
    if out.is_empty() {
        if let Err(e) = reward_capacity(doc) {
            finding(&mut out, "QUEST_REWARD_CAPACITY", "/", e);
        }
    }
    out
}

/// Static upper bound; gold counted by primary enemy; each item has global max-drop * 4.
pub fn reward_capacity(doc: &Value) -> Result<BTreeMap<u32, u128>> {
    let mut totals: BTreeMap<u32, u128> = BTreeMap::new();
    let mut max_drop: BTreeMap<u32, u64> = BTreeMap::new();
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
