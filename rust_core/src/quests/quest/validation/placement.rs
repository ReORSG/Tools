use super::super::{
    contract::{id, integer},
    waves::enemies,
};
use super::enemy::validate_enemy;
use super::finding::{Finding, finding, keys};
use crate::canonical;
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate_wave(w: &str, doc: &Value, status: &Value, out: &mut Vec<Finding>) {
    let wave = &doc[w];
    let path = format!("/{w}");
    let Some(wo) = wave.as_object() else {
        finding(out, "QUEST_WAVE_TYPE", &path, "Waveはオブジェクトです");
        return;
    };
    keys(
        out,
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
            out,
            "QUEST_PLACEMENT_TYPE",
            &base,
            "placementはオブジェクトです",
        );
        return;
    };
    match p["mode"].as_str() {
        Some("fixed") => {
            keys(
                out,
                po,
                &["mode", "slots"],
                &base,
                "QUEST_REQUIRED",
                "QUEST_PLACEMENT_UNKNOWN",
            );
            fixed(p, &base, status, out);
        }
        Some("auto") => {
            keys(
                out,
                po,
                &["mode", "min_count", "max_count", "candidates"],
                &base,
                "QUEST_REQUIRED",
                "QUEST_PLACEMENT_UNKNOWN",
            );
            automatic(p, &base, status, out);
        }
        _ => finding(
            out,
            "QUEST_PLACEMENT_MODE",
            format!("{base}/mode"),
            "fixedまたはautoが必要",
        ),
    }
}

fn fixed(p: &Value, base: &str, status: &Value, out: &mut Vec<Finding>) {
    let Some(slots) = p["slots"].as_object() else {
        finding(
            out,
            "QUEST_SLOTS_TYPE",
            format!("{base}/slots"),
            "slotsはオブジェクトです",
        );
        return;
    };
    if !(1..=9).contains(&slots.len()) {
        finding(
            out,
            "QUEST_ENEMY_COUNT",
            format!("{base}/slots"),
            "固定Waveは1～9体です",
        );
    }
    let mut occupied = BTreeSet::new();
    for (slot, e) in slots {
        let ep = format!("{base}/slots/{slot}");
        let Ok(primary) = canonical(slot, 1, 9) else {
            finding(out, "QUEST_SLOT_KEY", &ep, "基本配置は1～9です");
            continue;
        };
        validate_enemy(e, &ep, true, status, out);
        if !e.is_object() {
            continue;
        }
        let mut own = BTreeSet::from([primary]);
        if let Some(multi) = e["multi"].as_array() {
            if multi.len() > 8 {
                finding(
                    out,
                    "QUEST_MULTI_COUNT",
                    format!("{ep}/multi"),
                    "multiは最大8マスです",
                );
            }
            for (i, v) in multi.iter().enumerate() {
                match integer(v, 1, 9) {
                    None => finding(
                        out,
                        "QUEST_MULTI_VALUE",
                        format!("{ep}/multi/{i}"),
                        "追加占有は1～9です",
                    ),
                    Some(n) if !own.insert(n) => finding(
                        out,
                        "QUEST_MULTI_DUPLICATE",
                        format!("{ep}/multi/{i}"),
                        "追加占有の重複",
                    ),
                    _ => {}
                }
            }
        } else {
            finding(
                out,
                "QUEST_MULTI_TYPE",
                format!("{ep}/multi"),
                "multiは配列です",
            );
        }
        for n in own {
            if !occupied.insert(n) {
                finding(
                    out,
                    "QUEST_SLOT_OCCUPIED",
                    format!("{ep}/multi"),
                    format!("配置{n}が競合します"),
                );
            }
        }
    }
}

fn automatic(p: &Value, base: &str, status: &Value, out: &mut Vec<Finding>) {
    if !matches!((integer(&p["min_count"],1,9),integer(&p["max_count"],1,9)),(Some(a),Some(b))if a<=b)
    {
        finding(
            out,
            "QUEST_AUTO_COUNT_RANGE",
            base,
            "1 <= min_count <= max_count <= 9 が必要",
        );
    }
    if let Some(c) = p["candidates"].as_array().filter(|c| !c.is_empty()) {
        for (i, e) in c.iter().enumerate() {
            validate_enemy(e, &format!("{base}/candidates/{i}"), false, status, out);
        }
    } else {
        finding(
            out,
            "QUEST_AUTO_CANDIDATES",
            format!("{base}/candidates"),
            "空でない候補配列が必要",
        );
    }
}

pub(super) fn validate_counts(w: &str, doc: &Value, status: &Value, out: &mut Vec<Finding>) -> u64 {
    let p = &doc[w]["placement"];
    let entries = enemies(&doc[w]);
    let bosses = entries
        .iter()
        .filter(|(_, enemy)| enemy["bosstype"].as_u64().is_some_and(|kind| kind > 0))
        .count();
    let chests = entries
        .iter()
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
            out,
            "QUEST_CHEST_COUNT",
            format!("/{w}/placement"),
            "宝箱の配置数が上限を超えています",
        );
    }
    // 復元抽出の最大数 = ボス候補があれば全抽選回数。固定は主配置だけを数える。
    let maximum = if p["mode"] == "auto" && bosses > 0 {
        p["max_count"].as_u64().unwrap_or_default()
    } else {
        bosses as u64
    };
    if maximum > 1 {
        finding(
            out,
            "QUEST_WAVE_BOSS_COUNT",
            format!("/{w}/placement"),
            "1つのWaveに配置できるボスは最大1体です。",
        );
    }
    maximum
}
