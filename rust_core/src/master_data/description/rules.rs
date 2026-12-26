use super::terms::{cap, level, re, POWER, PROB};
use crate::effect_dictionary::{normalize, Rule};
use crate::masters::Kind;
use crate::Result;
use regex::Regex;
use serde_json::{json, Value};
use std::cell::OnceCell;
use std::collections::BTreeMap;

pub(super) fn csv_text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
}

pub(super) struct PreparedRule {
    rule: Rule,
    compiled: OnceCell<Result<CompiledRule>>,
}

struct CompiledRule {
    regex: Regex,
    names: Vec<(&'static str, &'static [&'static str])>,
}

impl PreparedRule {
    fn compiled(&self, kind: Kind) -> Result<&CompiledRule> {
        self.compiled
            .get_or_init(|| compile_rule(kind, &self.rule))
            .as_ref()
            .map_err(Clone::clone)
    }
}

fn compile_rule(kind: Kind, rule: &Rule) -> Result<CompiledRule> {
    let tokens = re(r"\{(power2|power|probability)\}");
    let pattern = normalize(&rule.phrase);
    let mut names = vec![];
    let mut expr = String::from("^");
    let mut last = 0;
    for c in tokens.captures_iter(&pattern) {
        let Some(m) = c.get(0) else { continue };
        expr.push_str(&regex::escape(&pattern[last..m.start()]));
        let key = match cap(&c, 1) {
            "power" => "power",
            "power2" => "power2",
            "probability" => "probability",
            _ => unreachable!("fixed token pattern"),
        };
        let labels = if key == "probability" {
            PROB
        } else if kind == Kind::Skill {
            POWER
        } else {
            &POWER[..7]
        };
        let mut ordered = labels.to_vec();
        ordered.sort_by_key(|x| std::cmp::Reverse(x.len()));
        expr.push_str(&format!(
            "({})",
            ordered
                .iter()
                .map(|x| regex::escape(x))
                .collect::<Vec<_>>()
                .join("|")
        ));
        names.push((key, labels));
        last = m.end();
    }
    expr.push_str(&regex::escape(&pattern[last..]));
    expr.push('$');
    let regex = Regex::new(&expr).map_err(|error| error.to_string())?;
    Ok(CompiledRule { regex, names })
}

pub(super) fn custom(
    kind: Kind,
    description: &str,
    rules: &[PreparedRule],
) -> Result<Option<Value>> {
    let fields: &[&str] = match kind {
        Kind::Skill => &[
            "MainEffect",
            "SubEffect",
            "MainEffectLevel",
            "SubEffectLevel",
            "ProbabilityLevel",
        ],
        Kind::Ability => &["Effect", "Condition", "EffectLevel"],
        Kind::Tactics => &[
            "Target",
            "LimitType",
            "Limit",
            "Effect",
            "EffectLevel",
            "Talent",
        ],
        _ => return Err("辞書種別不正".into()),
    };
    if rules.is_empty() {
        return Ok(None);
    }
    let text = normalize(description);
    for rule in rules {
        let compiled = rule.compiled(kind)?;
        let Some(c) = compiled.regex.captures(&text) else {
            continue;
        };
        let mut levels = BTreeMap::new();
        let mut invalid = false;
        for (i, (name, labels)) in compiled.names.iter().enumerate() {
            let n = level(cap(&c, i + 1), labels);
            if levels.insert(*name, n).is_some_and(|old| old != n) {
                invalid = true;
            }
        }
        if invalid {
            continue;
        }
        let row: Vec<_> = fields
            .iter()
            .map(|f| {
                let mut v = rule.rule.values.get(*f).cloned().unwrap_or_default();
                for name in ["power", "power2", "probability"] {
                    v = v.replace(
                        &format!("{{{name}}}"),
                        &levels.get(name).copied().unwrap_or(0).to_string(),
                    );
                }
                if f.ends_with("Level") || ["Talent", "Limit"].contains(f) {
                    if let Ok(n) = v.parse::<u64>() {
                        return json!(n);
                    }
                }
                json!(v)
            })
            .collect();
        return Ok(Some(json!(row)));
    }
    Ok(None)
}

pub(super) fn validated_rules(kind: Kind, schema: &Value) -> Result<Vec<PreparedRule>> {
    let rules: Vec<Rule> =
        serde_json::from_value(schema.get("dictionary_rules").cloned().unwrap_or(json!([])))
            .map_err(|e| e.to_string())?;
    Ok(crate::effect_dictionary::validate_rules(kind, &rules)?
        .into_iter()
        .map(|rule| PreparedRule {
            rule,
            compiled: OnceCell::new(),
        })
        .collect())
}
