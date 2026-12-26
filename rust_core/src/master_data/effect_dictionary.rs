//! User-defined source-master effect dictionary, no regex evaluation.
use crate::{
    masters::{Extensions, Kind},
    tactics, unsigned, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;
const TOKENS: [&str; 3] = ["{power}", "{power2}", "{probability}"];
const MAX_RULES: usize = 500;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub phrase: String,
    pub values: BTreeMap<String, String>,
    pub level_kind: String,
}
pub fn normalize(text: &str) -> String {
    text.nfkc()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '〜' || c == '～' { '~' } else { c })
        .collect()
}
fn field(s: &str, max: usize) -> Result<String> {
    if s.chars().count() > max || s.contains(['\0', '\r', '\n']) {
        return Err("辞書文字列長または制御文字不正".into());
    }
    Ok(s.trim().to_owned())
}
fn fields(kind: Kind) -> Result<&'static [&'static str]> {
    match kind {
        Kind::Skill => Ok(&[
            "MainEffect",
            "SubEffect",
            "MainEffectLevel",
            "SubEffectLevel",
            "ProbabilityLevel",
        ]),
        Kind::Ability => Ok(&["Effect", "Condition", "EffectLevel"]),
        Kind::Tactics => Ok(&[
            "Target",
            "LimitType",
            "Limit",
            "Effect",
            "EffectLevel",
            "Talent",
        ]),
        _ => Err("Offline Itemに効果辞書はありません".into()),
    }
}
fn parts(s: &str, sep: char, empty: bool) -> Result<Vec<&str>> {
    let values: Vec<_> = s.split(sep).collect();
    if values.len() > 64 {
        return Err("効果コード数上限超過".into());
    }
    for p in &values {
        if p.is_empty() && empty {
            continue;
        }
        if p.is_empty()
            || *p == "UNKNOWN"
            || !p.as_bytes()[0].is_ascii_uppercase()
            || !p
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err("効果コード不正".into());
        }
    }
    Ok(values)
}
fn level(s: &str, max: u64) -> Result<()> {
    if TOKENS.contains(&s) {
        if max < 7 && s != "{probability}" {
            return Err("確率段階に強度段階は使用できません".into());
        }
        return Ok(());
    }
    unsigned(s, 0, max)
        .map(|_| ())
        .map_err(|_| format!("段階値は0～{max}または対応する変数です。"))
}
fn kind_of(s: &str) -> Result<tactics::EffectKind> {
    match s {
        "strength" => Ok(tactics::EffectKind::Strength),
        "chance" => Ok(tactics::EffectKind::Chance),
        "control" => Ok(tactics::EffectKind::Control),
        _ => Err("段階種別不正".into()),
    }
}
pub fn validate_rules(kind: Kind, rules: &[Rule]) -> Result<Vec<Rule>> {
    let fields = fields(kind)?;
    if rules.len() > MAX_RULES {
        return Err("効果辞書件数上限超過".into());
    }
    let mut seen = BTreeSet::new();
    let mut levels = BTreeMap::new();
    let mut out = Vec::new();
    for rule in rules {
        let phrase = field(&rule.phrase, 400)?;
        let normalized = normalize(&phrase);
        if phrase.is_empty() || normalized.chars().count() > 400 || !seen.insert(normalized) {
            return Err("効果説明文が空・上限超過・重複しています".into());
        }
        let mut literal = phrase.clone();
        for token in TOKENS {
            literal = literal.replace(token, "");
        }
        if literal.contains(['{', '}']) {
            return Err("説明文の変数指定不正".into());
        }
        if rule.values.len() != fields.len() || fields.iter().any(|k| !rule.values.contains_key(*k))
        {
            return Err("辞書生成列不正".into());
        }
        let values = rule
            .values
            .iter()
            .map(|(k, v)| Ok((k.clone(), field(v, 512)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        for token in TOKENS {
            if values.values().any(|v| v.contains(token)) && !phrase.contains(token) {
                return Err("出力変数が説明文にありません".into());
            }
        }
        match kind {
            Kind::Skill => {
                parts(&values["MainEffect"], '+', false)?;
                parts(&values["SubEffect"], '+', true)?;
                for (k, max) in [
                    ("MainEffectLevel", 8),
                    ("SubEffectLevel", 8),
                    ("ProbabilityLevel", 5),
                ] {
                    level(&values[k], max)?;
                }
                if values["MainEffect"] == "FRIEND_ONE_REVIVE"
                    && !["0", "1", "2", "3", "4"].contains(&values["MainEffectLevel"].as_str())
                {
                    return Err("蘇生段階は0～4の固定値です".into());
                }
            }
            Kind::Ability => {
                for k in ["Effect", "Condition"] {
                    if parts(&values[k], '|', false)?.len() != 1 {
                        return Err("Ability効果・条件は1件です".into());
                    }
                }
                level(&values["EffectLevel"], 7)?;
            }
            Kind::Tactics => {
                let ts = parts(&values["Target"], '|', false)?;
                let es = parts(&values["Effect"], '|', false)?;
                let ls = values["EffectLevel"].split('|').collect::<Vec<_>>();
                let ks = rule.level_kind.split('|').collect::<Vec<_>>();
                if ts.len() != es.len() || ls.len() != es.len() || ks.len() != es.len() {
                    return Err("Tactics辞書の要素数不一致".into());
                }
                tactics::validate_limit(&values["LimitType"], &values["Limit"])?;
                if !["0", "1"].contains(&values["Talent"].as_str()) {
                    return Err("Talent不正".into());
                }
                for ((effect, l), k) in es.into_iter().zip(ls).zip(ks) {
                    let k = kind_of(k)?;
                    level(l, 7)?;
                    if k == tactics::EffectKind::Chance {
                        level(l, 5)?;
                    }
                    if k == tactics::EffectKind::Control && l != "0" {
                        return Err("制御系段階は0です".into());
                    }
                    if tactics::effect_kind(effect).is_some_and(|known| known != k)
                        || levels
                            .insert(effect.to_owned(), k)
                            .is_some_and(|old| old != k)
                    {
                        return Err("効果段階種別が競合します".into());
                    }
                }
            }
            _ => return Err("マスター種別不正".into()),
        }
        if kind != Kind::Tactics && rule.level_kind != "strength" {
            return Err("段階種別変更はTacticsのみです".into());
        }
        out.push(Rule {
            phrase,
            values,
            level_kind: rule.level_kind.clone(),
        });
    }
    Ok(out)
}
pub fn extensions(kind: Kind, rules: &[Rule]) -> Result<Extensions> {
    let rules = validate_rules(kind, rules)?;
    let mut ext = Extensions::default();
    let code_fields = match kind {
        Kind::Skill => ["MainEffect", "SubEffect"],
        Kind::Ability => ["Effect", "Condition"],
        Kind::Tactics => ["Target", "Effect"],
        _ => return Err("種別不正".into()),
    };
    for k in code_fields {
        ext.codes.insert(k.into(), BTreeSet::new());
    }
    for r in rules {
        for k in code_fields {
            let sep = if k == "SubEffect" { '+' } else { '|' };
            let s = ext.codes.get_mut(k).ok_or("内部コード列不正")?;
            s.extend(
                r.values[k]
                    .split(sep)
                    .filter(|p| !p.is_empty())
                    .map(str::to_owned),
            );
        }
        if kind == Kind::Tactics {
            for (code, k) in r.values["Effect"].split('|').zip(r.level_kind.split('|')) {
                ext.effect_kinds.insert(code.into(), kind_of(k)?);
            }
        }
    }
    Ok(ext)
}

fn ordered_rules(kind: Kind, rules: &[Rule]) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    let rows: Vec<_> = rules
        .iter()
        .map(|r| {
            let mut vals = Map::new();
            for field in fields(kind)? {
                vals.insert(
                    (*field).into(),
                    json!(r.values.get(*field).ok_or("辞書項目不正")?),
                );
            }
            Ok(json!({"phrase":r.phrase,"values":Value::Object(vals),"level_kind":r.level_kind}))
        })
        .collect::<Result<_>>()?;
    Ok(json!(rows))
}
pub const MAX_FILE: usize = 1024 * 1024;
const KINDS: [(&str, Kind); 3] = [
    ("skill", Kind::Skill),
    ("ability", Kind::Ability),
    ("tactics", Kind::Tactics),
];
pub fn load(raw: Option<&[u8]>) -> Result<serde_json::Value> {
    use serde_json::json;
    let Some(raw) = raw else {
        return Ok(
            json!({"version":1,"rules":{"skill":[],"ability":[],"tactics":[]},"sha256":null}),
        );
    };
    let mut doc = crate::json::parse(raw, MAX_FILE)?;
    if doc.as_object().is_none_or(|o| o.len() != 2)
        || doc["version"].as_u64() != Some(1)
        || doc["rules"].as_object().is_none_or(|o| o.len() != 3)
    {
        return Err("効果辞書形式不正".into());
    }
    if let Some(r) = doc["rules"]["tactics"].as_array_mut() {
        for row in r {
            if row["values"]["LimitType"] == "" && row["values"]["Limit"] == "" {
                row["values"]["Limit"] = json!("0");
            }
        }
    }
    let mut ordered = serde_json::Map::new();
    for (name, kind) in KINDS {
        let r: Vec<Rule> =
            serde_json::from_value(doc["rules"][name].clone()).map_err(|e| e.to_string())?;
        ordered.insert(
            name.into(),
            ordered_rules(kind, &validate_rules(kind, &r)?)?,
        );
    }
    doc["rules"] = serde_json::Value::Object(ordered);
    doc["sha256"] = json!(crate::resource::sha256(raw));
    Ok(doc)
}
pub fn change(
    raw: Option<&[u8]>,
    kind: Kind,
    rules: &[Rule],
    expected: &serde_json::Value,
) -> Result<serde_json::Value> {
    use serde_json::json;
    let mut doc = load(raw)?;
    if &doc["sha256"] != expected {
        return Err("辞書が外部で更新されています。再読込してください。".into());
    }
    let name = KINDS
        .iter()
        .find(|(_, k)| *k == kind)
        .ok_or("辞書種別不正")?
        .0;
    let rules = validate_rules(kind, rules)?;
    doc["rules"][name] = ordered_rules(kind, &rules)?;
    let content = serde_json::to_string(&json!({"version":1,"rules":doc["rules"]}))
        .map_err(|e| e.to_string())?;
    if content.len() > MAX_FILE {
        return Err("効果辞書サイズ上限超過".into());
    }
    Ok(
        json!({"kind":kind,"rules":rules,"content":content,"expected_sha256":expected,"sha256":crate::resource::sha256(content.as_bytes())}),
    )
}
