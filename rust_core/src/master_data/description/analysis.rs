use super::abilities::ability;
use super::rules::{csv_text, custom, validated_rules, PreparedRule};
use super::skills::skill;
use super::tactics_text::tactic;
use super::terms::MAX_DESCRIPTION;
use crate::masters::Kind;
use crate::{tactics, Result};
use serde_json::{json, Value};

pub fn analyze(kind: Kind, description: &str, row: &[String], schema: &Value) -> Result<Value> {
    let rules = validated_rules(kind, schema)?;
    analyze_with_rules(kind, description, row, schema, &rules)
}

pub fn analyze_batch(kind: Kind, rows: &[Vec<String>], schema: &Value) -> Result<Vec<Value>> {
    if rows.len() > 200 {
        return Err("説明文解析は1回につき200件までです。".into());
    }
    let rules = validated_rules(kind, schema)?;
    rows.iter()
        .map(|row| {
            let description = row.get(2).ok_or("説明文の列がありません")?;
            analyze_with_rules(kind, description, row, schema, &rules)
        })
        .collect()
}

fn analyze_with_rules(
    kind: Kind,
    description: &str,
    row: &[String],
    schema: &Value,
    rules: &[PreparedRule],
) -> Result<Value> {
    if description.len() > MAX_DESCRIPTION || row.len() != kind.columns().len() {
        return Err("説明文長またはCSV列数不正".into());
    }
    let columns: &[usize] = match kind {
        Kind::Skill => &[3, 4, 5, 6, 7],
        Kind::Ability => &[3, 4, 5],
        Kind::Tactics => &[4, 5, 6, 7, 8, 9],
        _ => return Err("説明文解析対象外".into()),
    };
    let raw = custom(kind, description, rules)?.unwrap_or_else(|| match kind {
        Kind::Skill => skill(description),
        Kind::Ability => ability(description),
        _ => tactic(description),
    });
    let mut proposed = row.to_vec();
    for (i, c) in columns.iter().enumerate() {
        proposed[*c] = csv_text(&raw[i]);
    }
    let changes: Vec<_> = columns
        .iter()
        .copied()
        .filter(|i| proposed[*i] != row[*i])
        .collect();
    let mut warnings = vec![];
    let blank = description.trim().is_empty();
    if blank {
        warnings.push("説明文が空欄です。");
    }
    let defined = |field: &str, code: &str| {
        schema["choices"][field]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == code))
    };
    match kind {
        Kind::Skill => {
            if raw[0] == "UNKNOWN" {
                warnings.push("主効果を分類できませんでした。");
            }
            if !defined("MainEffect", raw[0].as_str().unwrap_or("")) {
                warnings.push("主効果コードが現行マスターの定義にありません。");
            }
            if raw[1]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s.split('+').any(|x| !defined("SubEffect", x)))
            {
                warnings.push("追加効果コードが現行マスターの定義にありません。");
            }
            if raw[2].as_u64().unwrap_or(0) > (if raw[0] == "FRIEND_ONE_REVIVE" { 3 } else { 7 }) {
                warnings.push("主効果段階がCSVの定義範囲外です。");
            }
            if raw[3].as_u64().unwrap_or(0) > 7 || raw[4].as_u64().unwrap_or(0) > 5 {
                warnings.push("追加効果または確率段階がCSVの定義範囲外です。");
            }
        }
        Kind::Ability => {
            if raw[0] == "UNKNOWN" || raw[1] == "UNKNOWN" {
                warnings.push("効果または条件を分類できませんでした。");
            }
            if !defined("Effect", raw[0].as_str().unwrap_or("")) {
                warnings.push("効果コードが現行マスターの定義にありません。");
            }
            if !defined("Condition", raw[1].as_str().unwrap_or("")) {
                warnings.push("条件コードが現行マスターの定義にありません。");
            }
            if raw[2].as_u64().unwrap_or(0) > 7 {
                warnings.push("効果段階がCSVの定義範囲外です。");
            }
        }
        Kind::Tactics => {
            let (t, e, l) = (csv_text(&raw[0]), csv_text(&raw[3]), csv_text(&raw[4]));
            let ts: Vec<_> = t.split('|').collect();
            let es: Vec<_> = e.split('|').collect();
            let ls: Vec<_> = l.split('|').collect();
            if e.contains("UNKNOWN") {
                warnings.push("効果を分類できませんでした。");
            }
            if t.is_empty() || e.is_empty() || ts.len() != es.len() || ts.len() != ls.len() {
                warnings.push("複合効果のTarget・Effect・EffectLevelの要素数が一致しません。");
            }
            if ts.iter().any(|s| !defined("Target", s)) {
                warnings.push("Targetに現行マスターで未定義のコードがあります。");
            }
            if ts.contains(&"SELF") {
                warnings.push("SELFには推定対象が含まれる可能性があります。");
            }
            if es.iter().enumerate().any(|(i, e)| {
                let k = tactics::effect_kind(e);
                let custom = schema["custom_effect_kinds"][*e].as_str();
                let Some(n) = ls.get(i).and_then(|s| s.parse::<u64>().ok()) else {
                    return true;
                };
                let control = custom == Some("control") || k == Some(tactics::EffectKind::Control);
                let chance = custom == Some("chance") || k == Some(tactics::EffectKind::Chance);
                n > (if chance { 5 } else { 7 })
                    || control && n != 0
                    || !defined("Effect", e) && k.is_none()
            }) {
                warnings.push("EffectまたはEffectLevelが現行マスターの定義外です。");
            }
            if raw[1] == "" && raw[2] != json!(0) && raw[2] != "" {
                warnings.push("LimitTypeを特定できません。");
            }
        }
        _ => {}
    }
    let safe = !blank && !warnings.iter().any(|w| !w.contains("SELFには推定対象"));
    Ok(
        json!({"kind":kind,"raw":raw,"columns":columns,"proposed":proposed,"changes":changes,"warnings":warnings,"safe":safe,"blank":blank}),
    )
}
