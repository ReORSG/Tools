//! Quest authoring validation; no placement RNG or battle execution.
use crate::{canonical, json as strict_json, Result, MAX_SAFE_COUNT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_WAVE_DIGITS: usize = 18;
pub const MAX_STATUS: usize = 10_000;
pub const BOARD_ROWS: [[u8; 3]; 3] = [[9, 8, 7], [6, 5, 4], [3, 2, 1]];
pub const SPEED_LABELS: [&str; 33] = [
    "SS9", "SS8", "SS7", "SS6", "SS5", "SS4", "SS3", "SS2", "SS1", "SS+", "SS", "SS-", "S+", "S",
    "S-", "A+", "A", "A-", "B+", "B", "B-", "C+", "C", "C-", "D+", "D", "D-", "E+", "E", "E-",
    "F+", "F", "F-",
];
const STATUS_FIELDS: [&str; 10] = [
    "attribute",
    "hp",
    "attack",
    "defense",
    "speed",
    "skill1",
    "skill2",
    "gold",
    "objecttype",
    "animationeffect",
];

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
fn integer(v: &Value, min: u64, max: u64) -> Option<u64> {
    v.as_u64().filter(|n| (min..=max).contains(n))
}
fn id(v: &Value) -> Option<u32> {
    integer(v, 0, u32::MAX as u64).map(|n| n as u32)
}
fn positive_count(v: &Value) -> Option<u64> {
    integer(v, 1, MAX_SAFE_COUNT)
}
fn wave_digits(k: &str) -> Option<&str> {
    let s = k.strip_prefix("wave")?;
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        None
    } else {
        Some(s)
    }
}
pub fn sorted_waves(doc: &Value) -> Vec<String> {
    let Some(o) = doc.as_object() else {
        return vec![];
    };
    let mut names: Vec<_> = o
        .keys()
        .filter(|s| wave_digits(s).is_some())
        .cloned()
        .collect();
    names.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    names
}
pub fn parse(raw: &[u8]) -> Result<Value> {
    strict_json::parse(raw, MAX_BYTES)
}
pub fn speed_entries() -> Value {
    Value::Array(
        SPEED_LABELS
            .iter()
            .enumerate()
            .map(|(n, s)| json!({"label":s,"value":n}))
            .collect(),
    )
}
pub fn ensure_probability(value: &Value) -> Result<f64> {
    crate::decimal::Decimal::from_value(value)?.probability()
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
fn enemies(wave: &Value) -> Vec<(String, &Value)> {
    let p = &wave["placement"];
    match p["mode"].as_str() {
        Some("fixed") => p["slots"]
            .as_object()
            .map(|s| s.iter().map(|(k, v)| (k.clone(), v)).collect())
            .unwrap_or_default(),
        Some("auto") => p["candidates"]
            .as_array()
            .map(|s| {
                s.iter()
                    .enumerate()
                    .map(|(i, v)| (i.to_string(), v))
                    .collect()
            })
            .unwrap_or_default(),
        _ => vec![],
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
pub fn empty_quest() -> Value {
    json!({"clear_rewards":[],"enemy_status":{},"wave1":{"placement":{"mode":"fixed","slots":{}}}})
}
pub fn reorder_wave_keys(
    waves: &[String],
    source: usize,
    insertion: usize,
) -> Result<(Vec<String>, usize)> {
    if source >= waves.len() || insertion > waves.len() {
        return Err("Wave移動範囲外".into());
    }
    let mut out = waves.to_vec();
    let moved = out.remove(source);
    let index = insertion - usize::from(insertion > source);
    out.insert(index, moved);
    Ok((out, index))
}
pub fn reindex_waves(doc: &Value, order: &[String]) -> Result<Value> {
    let mut result = Map::new();
    for (idx, k) in order.iter().enumerate() {
        let w = doc.get(k).ok_or("Wave参照なし")?;
        if wave_digits(k).is_none() {
            return Err("Wave参照不正".into());
        }
        result.insert(format!("wave{}", idx + 1), w.clone());
    }
    Ok(Value::Object(result))
}
pub fn public_skill_id(v: &Value) -> Result<u32> {
    if let Some(s) = v.as_str() {
        return Ok(canonical(s, 0, (u32::MAX - 1) as u64)? as u32);
    }
    integer(v, 0, (u32::MAX - 1) as u64)
        .map(|n| n as u32)
        .ok_or("SkillID不正".into())
}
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

/// Validated compact export with numeric key order and stable field ordering.
/// Decimal values are emitted without binary floating-point conversion.
pub fn serialize(doc: &Value) -> Result<String> {
    let errors = validate(doc);
    if let Some(first) = errors.first() {
        return Err(format!(
            "書出し不可: {}（ほか{}件）",
            first.message,
            errors.len() - 1
        ));
    }
    fn j(v: &Value) -> Result<String> {
        crate::decimal::emit(v)
    }
    fn object(fields: Vec<(String, String)>) -> Result<String> {
        let mut items = Vec::new();
        for (k, v) in fields {
            items.push(format!("{}:{v}", j(&Value::String(k))?));
        }
        Ok(format!("{{{}}}", items.join(",")))
    }
    fn numeric(v: &Value) -> Result<Vec<(&String, &Value)>> {
        let mut rows = v
            .as_object()
            .ok_or("辞書形式不正")?
            .iter()
            .collect::<Vec<_>>();
        rows.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        Ok(rows)
    }
    fn enemy(v: &Value, fixed: bool) -> Result<String> {
        let mut fields = vec![("id".into(), j(&v["id"])?)];
        if fixed {
            let mut multi = v["multi"].as_array().ok_or("multi形式不正")?.clone();
            multi.sort_by_key(Value::as_u64);
            fields.push(("multi".into(), j(&Value::Array(multi))?));
        }
        let mut drops = vec![];
        for (k, d) in numeric(&v["drop"])? {
            drops.push((
                k.clone(),
                object(vec![
                    ("probability".into(), j(&d["probability"])?),
                    ("count".into(), j(&d["count"])?),
                ])?,
            ));
        }
        fields.push(("drop".into(), object(drops)?));
        fields.push(("bosstype".into(), j(&v["bosstype"])?));
        object(fields)
    }
    let mut fields = vec![("clear_rewards".into(), j(&doc["clear_rewards"])?)];
    let mut status = vec![];
    for (k, v) in numeric(&doc["enemy_status"])? {
        let mut s = vec![];
        for f in STATUS_FIELDS {
            s.push((f.into(), j(&v[f])?));
        }
        status.push((k.clone(), object(s)?));
    }
    fields.push(("enemy_status".into(), object(status)?));
    for w in sorted_waves(doc) {
        let p = &doc[&w]["placement"];
        let mut parts = vec![("mode".into(), j(&p["mode"])?)];
        if p["mode"] == "fixed" {
            let mut slots = vec![];
            for (k, v) in numeric(&p["slots"])? {
                slots.push((k.clone(), enemy(v, true)?));
            }
            parts.push(("slots".into(), object(slots)?));
        } else {
            parts.push(("min_count".into(), j(&p["min_count"])?));
            parts.push(("max_count".into(), j(&p["max_count"])?));
            let mut candidates = Vec::new();
            for v in p["candidates"].as_array().ok_or("候補形式不正")? {
                candidates.push(enemy(v, false)?);
            }
            parts.push(("candidates".into(), format!("[{}]", candidates.join(","))));
        }
        fields.push((w, object(vec![("placement".into(), object(parts)?)])?));
    }
    let output = object(fields)?;
    if output.len() > MAX_BYTES {
        return Err("Quest保存サイズ上限超過".into());
    }
    if !validate(&parse(output.as_bytes())?).is_empty() {
        return Err("Quest出力の再検証に失敗".into());
    }
    Ok(output)
}

#[derive(Serialize)]
pub struct ReferenceFinding {
    pub severity: &'static str,
    pub code: &'static str,
    pub path: String,
    pub message: String,
}
/// Pure reference checks. None means catalog unavailable, not an empty catalog.
pub fn references(
    doc: &Value,
    enemy_ids: Option<&BTreeSet<u32>>,
    skills: Option<&BTreeSet<u32>>,
    items: Option<&BTreeSet<u32>>,
) -> Vec<ReferenceFinding> {
    let mut out = vec![];
    let mut add = |severity, code, path: String, message: String| {
        out.push(ReferenceFinding {
            severity,
            code,
            path,
            message,
        })
    };
    if enemy_ids.is_none() {
        add(
            "unverified",
            "ENEMY_DIRECTORY_MISSING",
            "/".into(),
            "敵素材未確認".into(),
        );
    }
    if skills.is_none() {
        add(
            "unverified",
            "SKILLS_UNVERIFIED",
            "/".into(),
            "Skill Master未確認".into(),
        );
    }
    if items.is_none() {
        add(
            "unverified",
            "ITEMS_UNVERIFIED",
            "/".into(),
            "Offline Item CSV未確認".into(),
        );
    }
    if let Some(status) = doc["enemy_status"].as_object() {
        for (k, e) in status {
            if !e.is_object() {
                continue;
            }
            let mut resolved = vec![];
            for f in ["skill1", "skill2"] {
                let path = format!("/enemy_status/{k}/{f}");
                match public_skill_id(&e[f]) {
                    Ok(n) => {
                        resolved.push(n);
                        if n != 0 && skills.is_some_and(|s| !s.contains(&n)) {
                            add(
                                "reference_error",
                                "SKILL_NOT_FOUND",
                                path,
                                format!("Skill ID {n} がありません"),
                            );
                        }
                    }
                    Err(e) => add("reference_error", "SKILL_NOT_FOUND", path, e),
                }
            }
            if resolved.len() == 2 && resolved[0] != 0 && resolved[0] == resolved[1] {
                add(
                    "reference_error",
                    "SKILL_DUPLICATE",
                    format!("/enemy_status/{k}/skill2"),
                    "同一非ゼロSkill ID".into(),
                );
            }
        }
    }
    if let Some(items) = items {
        if let Some(rewards) = doc["clear_rewards"].as_array() {
            for (i, r) in rewards.iter().enumerate() {
                if id(&r["item_id"]).is_some_and(|n| !items.contains(&n)) {
                    add(
                        "reference_error",
                        "REWARD_ITEM_NOT_FOUND",
                        format!("/clear_rewards/{i}/item_id"),
                        "初回報酬ItemIDがありません".into(),
                    );
                }
            }
        }
    }
    for w in sorted_waves(doc) {
        let wave = &doc[&w];
        let group = if wave["placement"]["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (place, e) in enemies(wave) {
            let path = format!("/{w}/placement/{group}/{place}");
            if id(&e["id"]).is_some_and(|n| enemy_ids.is_some_and(|s| !s.contains(&n))) {
                add(
                    "warning",
                    "ENEMY_ASSET_NOT_FOUND",
                    format!("{path}/id"),
                    "Enemyの既定プレビュー素材がありません".into(),
                );
            }
            if let (Some(items), Some(drops)) = (items, e["drop"].as_object()) {
                for key in drops.keys() {
                    if canonical(key, 1, u32::MAX as u64)
                        .ok()
                        .is_none_or(|n| !items.contains(&(n as u32)))
                    {
                        add(
                            "reference_error",
                            "ITEM_NOT_FOUND",
                            format!("{path}/drop/{key}"),
                            "ItemIDがありません".into(),
                        );
                    }
                }
            }
        }
    }
    out
}

pub fn empty_wave(mode: &str) -> Result<Value> {
    match mode {
        "fixed" => Ok(json!({"placement":{"mode":"fixed","slots":{}}})),
        "auto" => {
            Ok(json!({"placement":{"mode":"auto","min_count":1,"max_count":1,"candidates":[]}}))
        }
        _ => Err("配置方式不正".into()),
    }
}
pub fn wave_mode(wave: &Value) -> &str {
    wave["placement"]["mode"].as_str().unwrap_or("")
}
pub fn wave_enemies(wave: &Value) -> Value {
    Value::Object(
        enemies(wave)
            .into_iter()
            .map(|(k, v)| (k, v.clone()))
            .collect(),
    )
}
pub fn occupied_slots(wave: &Value) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    if wave_mode(wave) != "fixed" {
        return out;
    }
    for (k, v) in enemies(wave) {
        if !v.is_object() {
            continue;
        }
        if let Ok(n) = k.parse::<u32>() {
            if (1..=9).contains(&n) {
                out.entry(n).or_insert_with(|| k.clone());
            }
            if let Some(multi) = v["multi"].as_array() {
                for slot in multi {
                    if let Some(n) = integer(slot, 1, 9) {
                        out.entry(n as u32).or_insert_with(|| k.clone());
                    }
                }
            }
        }
    }
    out
}
pub fn integer_fields(doc: &Value) -> Vec<String> {
    let mut out = vec![];
    if let Some(a) = doc["clear_rewards"].as_array() {
        for (i, r) in a.iter().enumerate() {
            if r.get("item_id").is_some() {
                out.push(format!("/clear_rewards/{i}/item_id"));
            }
        }
    }
    if let Some(s) = doc["enemy_status"].as_object() {
        for (id, r) in s {
            for key in [
                "attribute",
                "speed",
                "gold",
                "skill1",
                "skill2",
                "objecttype",
                "animationeffect",
            ] {
                if r.get(key).is_some() {
                    out.push(format!("/enemy_status/{}/{key}", pointer_segment(id)));
                }
            }
        }
    }
    for w in sorted_waves(doc) {
        let p = &doc[&w]["placement"];
        for k in ["min_count", "max_count"] {
            if p.get(k).is_some() {
                out.push(format!("/{w}/placement/{k}"));
            }
        }
        let group = if p["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (k, e) in enemies(&doc[&w]) {
            let base = format!("/{w}/placement/{group}/{}", pointer_segment(&k));
            for f in ["id", "bosstype"] {
                if e.get(f).is_some() {
                    out.push(format!("{base}/{f}"));
                }
            }
            if let Some(m) = e["multi"].as_array() {
                for i in 0..m.len() {
                    out.push(format!("{base}/multi/{i}"));
                }
            }
        }
    }
    out
}
pub fn invalid_reward_counts(doc: &Value) -> Vec<String> {
    let mut out = vec![];
    if let Some(a) = doc["clear_rewards"].as_array() {
        for (i, r) in a.iter().enumerate() {
            if r.get("count").is_some_and(|v| positive_count(v).is_none()) {
                out.push(format!("/clear_rewards/{i}/count"));
            }
        }
    }
    for w in sorted_waves(doc) {
        let group = if doc[&w]["placement"]["mode"] == "fixed" {
            "slots"
        } else {
            "candidates"
        };
        for (k, e) in enemies(&doc[&w]) {
            if let Some(o) = e["drop"].as_object() {
                for (id, r) in o {
                    if r.get("count").is_some_and(|v| positive_count(v).is_none()) {
                        out.push(format!(
                            "/{w}/placement/{group}/{}/drop/{}/count",
                            pointer_segment(&k),
                            pointer_segment(id)
                        ));
                    }
                }
            }
        }
    }
    out
}

fn pointer_segment(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn decimal_token(value: &Value) -> bool {
    value
        .as_number()
        .is_some_and(|number| number.to_string().contains(['.', 'e', 'E']))
}

/// Preserve invalid integer tokens as editable strings before a JavaScript number conversion.
pub fn editor_open(raw: &[u8]) -> Result<Value> {
    let mut document = parse(raw)?;
    if !document.is_object() {
        return Err("Quest root must be an object".into());
    }
    let findings = validate(&document);
    for path in invalid_reward_counts(&document) {
        if let Some(value) = document.pointer_mut(&path).filter(|v| v.is_number()) {
            *value = json!(value.to_string());
        }
    }
    for path in integer_fields(&document) {
        if let Some(value) = document.pointer_mut(&path).filter(|v| decimal_token(v)) {
            *value = json!(value.to_string());
        }
    }
    Ok(json!({"document":document,"findings":findings}))
}

pub fn editor_json_check(raw: &[u8]) -> Result<Value> {
    let doc = parse(raw)?;
    if !doc.is_object() {
        return Err("Quest root must be an object".into());
    }
    if let Some(path) = invalid_reward_counts(&doc).first() {
        return Err(format!(
            "{path}: count must be an exact JSON integer between 1 and {MAX_SAFE_COUNT}"
        ));
    }
    for path in integer_fields(&doc) {
        if doc
            .pointer(&path)
            .is_some_and(|v| v.is_null() || decimal_token(v))
        {
            return Err(format!(
                "{path}: an exact integer or valid Skill reference is required"
            ));
        }
    }
    Ok(json!({"valid":true}))
}

/// Wave keys shown by the editor include invalid numeric names so they can be repaired.
pub fn editor_wave_keys(doc: &Value) -> Vec<String> {
    let mut names = doc
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .filter(|key| {
            key.strip_prefix("wave").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    names.sort_by(|a, b| {
        let a = a[4..].trim_start_matches('0');
        let b = b[4..].trim_start_matches('0');
        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
    });
    names
}

pub fn editor_wave_change(
    document: &Value,
    selected: &str,
    action: &str,
    mode: Option<&str>,
) -> Result<Value> {
    let mut doc = document.as_object().ok_or("Invalid Quest root")?.clone();
    let mut waves = editor_wave_keys(document);
    let index = waves.iter().position(|key| key == selected);
    if action == "add" {
        let next = waves
            .last()
            .map(|key| key[4..].parse::<u64>())
            .transpose()
            .map_err(|_| "Invalid Wave index")?
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("Wave index overflow")?;
        let key = format!("wave{next}");
        doc.insert(key.clone(), empty_wave("fixed")?);
        return Ok(json!({"document":doc,"selected":key}));
    }
    let index = index.ok_or("No selected Wave")?;
    if action == "mode" {
        let wave = doc
            .get_mut(selected)
            .and_then(Value::as_object_mut)
            .ok_or("Invalid Wave")?;
        wave.insert(
            "placement".into(),
            empty_wave(mode.ok_or("Missing mode")?)?["placement"].clone(),
        );
        return Ok(json!({"document":doc,"selected":selected}));
    }
    let originals = waves.clone();
    let selected_index = match action {
        "copy" => {
            waves.insert(index + 1, selected.to_owned());
            index + 1
        }
        "up" if index > 0 => {
            waves.swap(index, index - 1);
            index - 1
        }
        "down" if index + 1 < waves.len() => {
            waves.swap(index, index + 1);
            index + 1
        }
        "delete" => {
            waves.remove(index);
            index.min(waves.len().saturating_sub(1))
        }
        _ => return Err("Invalid Wave editing action".into()),
    };
    for key in originals {
        doc.shift_remove(&key);
    }
    if waves.is_empty() {
        doc.insert("wave1".into(), empty_wave("fixed")?);
    }
    for (i, key) in waves.iter().enumerate() {
        doc.insert(format!("wave{}", i + 1), document[key].clone());
    }
    Ok(json!({"document":doc,"selected":format!("wave{}",selected_index+1)}))
}

pub fn editor_status_references(document: &Value) -> BTreeSet<String> {
    editor_wave_keys(document)
        .iter()
        .flat_map(|wave| enemies(&document[wave]))
        .filter_map(|(_, enemy)| id(&enemy["id"]).map(|id| id.to_string()))
        .collect()
}

pub fn editor_status_value(kind: &str, raw: &str) -> Result<Value> {
    let value = raw.trim();
    if value.is_empty() {
        return if ["animationeffect", "bosstype"].contains(&kind) {
            Ok(json!(0))
        } else {
            Err("Required value missing".into())
        };
    }
    match kind {
        "animationeffect" | "bosstype" | "objecttype" => {
            let negative = value.starts_with('-');
            let digits = value.strip_prefix('-').unwrap_or(value);
            let magnitude = canonical(digits, 0, i32::MAX as u64 + u64::from(negative))? as i64;
            let number = if negative { -magnitude } else { magnitude };
            let valid = match kind {
                "animationeffect" => true,
                "bosstype" => (0..=3).contains(&number),
                _ => (0..=2).contains(&number),
            };
            if !valid {
                return Err("Integer value out of range".into());
            }
            Ok(json!(number))
        }
        "attribute" => Ok(json!(canonical(value, 0, 3)?)),
        "speed" => Ok(json!(canonical(value, 0, 32)?)),
        "gold" => Ok(json!(canonical(value, 0, u32::MAX as u64)?)),
        "number" => {
            let number = value.parse::<f64>().map_err(|_| "Invalid numeric value")?;
            if number < 0.0 || !number.is_finite() || !(number as f32).is_finite() {
                return Err("Nonnegative finite f32 value required".into());
            }
            Ok(json!(number))
        }
        "identifier" => {
            Ok(public_skill_id(&json!(raw)).map_or_else(|_| json!(raw), |id| json!(id)))
        }
        _ => Err("Unknown Quest status field".into()),
    }
}

pub fn editor_percent(raw: &str) -> Result<Value> {
    // probability = displayed percentage / 100, preserving exact decimal input.
    let decimal = crate::decimal::Decimal::parse(raw.trim())?.shift(-2)?;
    decimal.probability()?;
    Ok(Value::Number(decimal.number()?))
}

pub fn editor_drop_tsv(text: &str) -> Result<Value> {
    let mut drops = Map::new();
    let lines = text.trim().lines().collect::<Vec<_>>();
    if lines.is_empty() || lines.len() > 1000 {
        return Err("Drop TSV must contain 1 to 1000 rows".into());
    }
    for (index, line) in lines.into_iter().enumerate() {
        let cols = line.split('\t').map(str::trim).collect::<Vec<_>>();
        if cols.len() != 3 {
            return Err(format!("TSV line {}: expected three fields", index + 1));
        }
        let id = canonical(cols[0], 1, u32::MAX as u64)?.to_string();
        let probability = editor_percent(cols[1])?;
        let count = canonical(cols[2], 1, MAX_SAFE_COUNT)?;
        if drops
            .insert(id, json!({"probability":probability,"count":count}))
            .is_some()
        {
            return Err(format!("TSV line {}: duplicate Item ID", index + 1));
        }
    }
    Ok(Value::Object(drops))
}
