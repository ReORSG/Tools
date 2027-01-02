mod enemy;
mod finding;
mod placement;
mod rewards;

use super::{
    contract::MAX_WAVE_DIGITS,
    waves::{sorted_waves, wave_digits},
};
use enemy::validate_status;
use finding::finding;
pub use finding::Finding;
pub use rewards::reward_capacity;
use rewards::validate_rewards;
use serde_json::Value;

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
    if doc["ap_cost"]
        .as_u64()
        .is_none_or(|cost| u32::try_from(cost).is_err())
    {
        finding(
            &mut out,
            "QUEST_AP_COST",
            "/ap_cost",
            "消費APは必須のu32整数です",
        );
    }
    for key in ["difficulty", "clear_exp"] {
        if o.get(key).is_some_and(|value| !value.is_number()) {
            finding(
                &mut out,
                "QUEST_EXPERIENCE_TYPE",
                format!("/{key}"),
                "JSON数値を入力してください。",
            );
        }
    }
    let status = &doc["enemy_status"];
    validate_status(status, &mut out);
    validate_rewards(&doc["clear_rewards"], &mut out);
    let waves = sorted_waves(doc);
    for key in o.keys() {
        if [
            "ap_cost",
            "difficulty",
            "clear_exp",
            "enemy_status",
            "clear_rewards",
        ]
        .contains(&key.as_str())
        {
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
        placement::validate_wave(w, doc, status, &mut out);
    }
    if out.is_empty() {
        // Quest最大ボス数 = 各Waveの最大出現数の和。
        let bosses: u64 = waves
            .iter()
            .map(|w| placement::validate_counts(w, doc, status, &mut out))
            .sum();
        if bosses > 4 {
            finding(
                &mut out,
                "QUEST_BOSS_COUNT",
                "/",
                format!("全Waveで最大{bosses}体のボスが出現します。4体以下にしてください。"),
            );
        }
    }
    if out.is_empty() {
        if let Err(e) = reward_capacity(doc) {
            finding(&mut out, "QUEST_REWARD_CAPACITY", "/", e);
        }
    }
    out
}
