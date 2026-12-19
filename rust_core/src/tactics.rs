use crate::{master_codes::*, unsigned, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Strength,
    Chance,
    Control,
}
pub fn effect_kind(value: &str) -> Option<EffectKind> {
    let bare = CONDITION_PREFIXES
        .iter()
        .find_map(|p| value.strip_prefix(*p))
        .unwrap_or(value);
    let base = bare
        .strip_prefix("BUFF_")
        .or_else(|| bare.strip_prefix("DEBUFF_"))
        .is_some_and(|s| BUFF_PARAMETERS.contains(&s))
        || SPECIAL_EFFECTS.contains(&bare);
    if !base {
        return None;
    }
    Some(if bare.ends_with("_CHANCE") {
        EffectKind::Chance
    } else if CONTROL_EFFECTS.contains(&bare) {
        EffectKind::Control
    } else {
        EffectKind::Strength
    })
}
pub fn validate_limit(kind: &str, value: &str) -> Result<()> {
    let (min, max) = match kind {
        "" => (0, 0),
        "Time" => (1, (u32::MAX / 60) as u64),
        "Count" => (1, u32::MAX as u64),
        _ => return Err("LimitType不正".into()),
    };
    unsigned(value, min, max).map(|_| ())
}
pub fn validate_row(
    row: &[String],
    line: usize,
    extra_targets: &BTreeSet<String>,
    extra_effects: &BTreeMap<String, EffectKind>,
) -> Result<Vec<String>> {
    if row.len() != 11 {
        return Err("Tactics CSVは11列必要です".into());
    }
    let mut warnings = vec![];
    unsigned(&row[3], 0, 100)?;
    unsigned(&row[10], 0, u32::MAX as u64)?;
    validate_limit(&row[5], &row[6])?;
    if !["0", "1"].contains(&row[9].as_str()) {
        return Err("Talentは0または1です".into());
    }
    let (targets, effects, levels) = (&row[4], &row[7], &row[8]);
    if targets.is_empty() && effects.is_empty() {
        if levels != "0" {
            return Err("未検出時のEffectLevelは0です".into());
        }
        if !row[2].is_empty() {
            warnings.push(format!(
                "{line}行目の効果コードが未設定です。説明文の手動照合が必要です。"
            ));
        }
        return Ok(warnings);
    }
    if targets.is_empty() || effects.is_empty() {
        return Err("TargetとEffectは両方必要です".into());
    }
    let (ts, es, ls) = (
        targets.split('|').collect::<Vec<_>>(),
        effects.split('|').collect::<Vec<_>>(),
        levels.split('|').collect::<Vec<_>>(),
    );
    if ts.len() != es.len() || es.len() != ls.len() || es.len() > 256 {
        return Err("Target/Effect/EffectLevelの数または上限が不正".into());
    }
    let mut has_self = false;
    for ((target, effect), level) in ts.into_iter().zip(es).zip(ls) {
        if !TARGETS.contains(&target) && !extra_targets.contains(target) {
            return Err(format!("Target未定義: {target}"));
        }
        let kind = effect_kind(effect)
            .or_else(|| extra_effects.get(effect).copied())
            .ok_or_else(|| format!("Effect未定義: {effect}"))?;
        let max = match kind {
            EffectKind::Chance => 5,
            EffectKind::Control => 0,
            EffectKind::Strength => 7,
        };
        unsigned(level, 0, max)?;
        has_self |= target == "SELF";
    }
    if has_self {
        warnings.push(format!(
            "{line}行目のSELF は対象が推定値ではないか確認してください。"
        ));
    }
    Ok(warnings)
}
