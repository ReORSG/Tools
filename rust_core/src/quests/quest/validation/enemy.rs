use super::super::contract::{
    ensure_probability, id, integer, positive_count, MAX_STATUS, SPEED_LABELS, STATUS_FIELDS,
};
use super::finding::{finding, keys, Finding};
use crate::canonical;
use serde_json::Value;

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

pub(super) fn validate_enemy(
    v: &Value,
    base: &str,
    fixed: bool,
    status: &Value,
    out: &mut Vec<Finding>,
) {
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

pub(super) fn validate_status(status: &Value, out: &mut Vec<Finding>) {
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
