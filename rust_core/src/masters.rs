//! Skill, Ability, Tactics, Offline Item editable source CSV syntax.
//! This is not runtime/protobuf conversion and never asserts runtime readiness.
use crate::{canonical, csv, master_codes::*, tactics, unsigned, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const MAX_ROWS: usize = 20_000;
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const SKILL_COLUMNS: [&str; 9] = [
    "ID",
    "Name",
    "Description",
    "MainEffect",
    "SubEffect",
    "MainEffectLevel",
    "SubEffectLevel",
    "ProbabilityLevel",
    "IconID",
];
pub const ABILITY_COLUMNS: [&str; 7] = [
    "ID",
    "Name",
    "Description",
    "Effect",
    "Condition",
    "EffectLevel",
    "Attribute",
];
pub const TACTICS_COLUMNS: [&str; 11] = [
    "ID",
    "Name",
    "Description",
    "TP",
    "Target",
    "LimitType",
    "Limit",
    "Effect",
    "EffectLevel",
    "Talent",
    "IconID",
];
pub const ITEM_COLUMNS: [&str; 3] = ["ID", "Name", "IconFileName"];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Skill,
    Ability,
    Tactics,
    OfflineItem,
}
impl Kind {
    pub fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Skill => &SKILL_COLUMNS,
            Self::Ability => &ABILITY_COLUMNS,
            Self::Tactics => &TACTICS_COLUMNS,
            Self::OfflineItem => &ITEM_COLUMNS,
        }
    }
}
/// Caller supplies previously validated dictionary extensions, not filesystem paths.
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Extensions {
    #[serde(default)]
    pub codes: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub effect_kinds: BTreeMap<String, tactics::EffectKind>,
}
impl Extensions {
    fn contains(&self, field: &str, code: &str) -> bool {
        self.codes.get(field).is_some_and(|s| s.contains(code))
    }
}
#[derive(Serialize)]
pub struct Validated {
    pub rows: Vec<Vec<String>>,
    pub count: usize,
    pub warnings: Vec<String>,
    pub schema_status: &'static str,
    pub runtime_ready: bool,
}
fn ability_strength(code: &str) -> bool {
    ABILITY_STRENGTH.contains(&code)
}
fn ability_chance(code: &str) -> bool {
    ABILITY_CHANCE.contains(&code)
}
pub fn parse_csv(kind: Kind, raw: &[u8]) -> Result<Vec<Vec<String>>> {
    let text = csv::decode(raw, false, MAX_BYTES)?;
    if kind == Kind::OfflineItem {
        let mut records = csv::parse_editor(&text, MAX_BYTES, MAX_ROWS + 1)?.into_iter();
        let header = records.next().ok_or("OfflineItem CSV header missing")?;
        if header != ITEM_COLUMNS {
            return Err("OfflineItem CSV requires ID,Name,IconFileName".into());
        }
        return records
            .enumerate()
            .map(|(index, row)| {
                if row.len() != ITEM_COLUMNS.len() {
                    Err(format!(
                        "{}: OfflineItem CSV requires exactly three columns",
                        index + 2
                    ))
                } else {
                    Ok(row)
                }
            })
            .collect();
    }
    csv::records(&text, kind.columns(), MAX_BYTES, MAX_ROWS, false)
}

pub fn reference_ids(kind: Kind, text: &str) -> Result<BTreeSet<u32>> {
    let maximum = match kind {
        Kind::Skill => u32::MAX - 1,
        Kind::Tactics => u16::MAX as u32,
        _ => return Err("参照マスター種別不正".into()),
    };
    // Reference loading validates ID columns without requiring complete effect definitions.
    let (limit, max_rows) = if kind == Kind::Skill {
        (csv::MAX_BYTES, usize::MAX)
    } else {
        (MAX_BYTES, MAX_ROWS)
    };
    let rows = csv::records(text, kind.columns(), limit, max_rows, kind == Kind::Skill)?;
    let mut ids = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let id = unsigned(row[0].trim(), 1, u64::from(maximum))? as u32;
        if !ids.insert(id) {
            return Err(format!(
                "Master CSV {}行目のIDが重複しています。",
                index + 2
            ));
        }
    }
    Ok(ids)
}
pub fn validate_rows(kind: Kind, rows: &[Vec<String>], ext: &Extensions) -> Result<Validated> {
    if rows.len() > MAX_ROWS {
        return Err("Master CSV行数上限超過".into());
    }
    let mut ids = BTreeSet::new();
    let mut warnings = vec![];
    let empty = BTreeSet::new();
    for (i, row) in rows.iter().enumerate() {
        let line = i + 2;
        if row.len() != kind.columns().len() || row.iter().any(|s| s.contains('\0')) {
            return Err(format!("{line}行目: Master列または文字が不正です"));
        }
        let id = match kind {
            Kind::OfflineItem => canonical(&row[0], 1, u32::MAX as u64)?,
            Kind::Tactics => unsigned(&row[0], 1, u16::MAX as u64)?,
            _ => unsigned(&row[0], 1, (u32::MAX - 1) as u64)?,
        };
        if !ids.insert(id) {
            return Err(format!("{line}行目: ID重複"));
        }
        match kind {
            Kind::OfflineItem => {
                let icon = &row[2];
                if !icon.is_empty()
                    && (icon.contains(['/', '\\', ':'])
                        || icon.chars().any(char::is_control)
                        || !icon
                            .rsplit_once('.')
                            .is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty()))
                {
                    return Err(format!("{line}: invalid IconFileName"));
                }
                let official = match id {
                    1 => Some("聖王石"),
                    2 => Some("ゴールド"),
                    3 => Some("騎士ポイント"),
                    4 => Some("騎士メダル"),
                    _ => None,
                };
                if let Some(name) = official.filter(|name| *name != row[1]) {
                    return Err(format!(
                        "{line}行目のName: ID {id} の正式名称は {name} です。"
                    ));
                }
            }
            Kind::Skill => {
                let main = row[3].as_str();
                let subs = if row[4].is_empty() {
                    vec![]
                } else {
                    row[4].split('+').collect::<Vec<_>>()
                };
                if !SKILL_MAIN_EFFECTS.contains(&main) && !ext.contains("MainEffect", main) {
                    return Err(format!("{line}行目: MainEffect未定義"));
                }
                if subs
                    .iter()
                    .any(|s| !SKILL_SUB_EFFECTS.contains(s) && !ext.contains("SubEffect", s))
                {
                    return Err(format!("{line}行目: SubEffect未定義"));
                }
                let main_level =
                    unsigned(&row[5], 0, if main == "FRIEND_ONE_REVIVE" { 4 } else { 8 })?;
                let sub_level = unsigned(&row[6], 0, 8)?;
                let probability = unsigned(&row[7], 0, 5)?;
                unsigned(&row[8], 0, u32::MAX as u64)?;
                if SKILL_MAIN_EFFECTS.contains(&main)
                    && !SKILL_MAIN_NO_STRENGTH.contains(&main)
                    && !SKILL_STATUS_MAIN.contains(&main)
                    && main_level == 0
                {
                    return Err("MainEffectLevelの有効段階が必要".into());
                }
                if subs.iter().any(|s| SKILL_SUB_STRENGTH.contains(s)) && sub_level == 0 {
                    return Err("SubEffectLevelの有効段階が必要".into());
                }
                let doubles = subs.iter().filter(|s| **s == "DAMAGE_X2").count();
                if doubles > 0 && (!SKILL_DAMAGE_MAIN.contains(&main) || doubles != 1) {
                    return Err("DAMAGE_X2は攻撃主効果に1件のみ".into());
                }
                if (SKILL_STATUS_MAIN.contains(&main) || doubles > 0) && probability == 0 {
                    return Err("ProbabilityLevelの有効段階が必要".into());
                }
            }
            Kind::Ability => {
                let effect = row[3].as_str();
                let condition = row[4].as_str();
                if !ABILITY_EFFECTS.contains(&effect) && !ext.contains("Effect", effect) {
                    return Err(format!("{line}行目のEffect: 未定義のコード {effect:?}"));
                }
                if !ABILITY_CONDITIONS.contains(&condition) && !ext.contains("Condition", condition)
                {
                    return Err("Ability Condition未定義".into());
                }
                let level = unsigned(&row[5], 0, 7)?;
                if ability_strength(effect) && level == 0 {
                    return Err("数値効果は有効段階が必要".into());
                }
                if ["SELF_EVADE", "SELF_COUNTER", "SELF_EVADE_COUNTER"].contains(&effect)
                    && (condition != "ON_ENEMY_ATTACK" || !(1..=5).contains(&level))
                {
                    return Err("被攻撃時Condition/EffectLevel不正".into());
                }
                if ability_chance(effect) && condition != "ALWAYS" && !(1..=5).contains(&level) {
                    return Err("確率専用効果は1～5が必要".into());
                }
                if !["", "0", "1", "2", "3"].contains(&row[6].as_str()) {
                    return Err("Attribute不正".into());
                }
            }
            Kind::Tactics => warnings.extend(tactics::validate_row(
                row,
                line,
                ext.codes.get("Target").unwrap_or(&empty),
                &ext.effect_kinds,
            )?),
        }
    }
    Ok(Validated {
        rows: rows.to_vec(),
        count: rows.len(),
        warnings,
        schema_status: if kind == Kind::Tactics {
            "confirmed_editor"
        } else {
            "confirmed_source"
        },
        runtime_ready: false,
    })
}
pub fn encode_rows(kind: Kind, rows: &[Vec<String>], ext: &Extensions) -> Result<String> {
    validate_rows(kind, rows, ext)?;
    csv::encode(kind.columns(), rows, false, false, MAX_BYTES)
}
pub fn metadata(
    kind: Kind,
    rules: &[crate::effect_dictionary::Rule],
    revision: Option<&str>,
) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    let (name, default) = match kind {
        Kind::Skill => ("skill", "confirmed_source"),
        Kind::Ability => ("ability", "confirmed_source"),
        Kind::Tactics => ("tactics", "confirmed_editor"),
        Kind::OfflineItem => ("offline_item", "confirmed_source"),
    };
    let mut choices = Map::new();
    let ext = if kind == Kind::OfflineItem {
        Extensions::default()
    } else {
        crate::effect_dictionary::extensions(kind, rules)?
    };
    let mut option = |k: &str, base: &[&str]| {
        let mut values: Vec<String> = base.iter().map(|s| (*s).into()).collect();
        if let Some(extra) = ext.codes.get(k) {
            for c in extra {
                if !values.contains(c) {
                    values.push(c.clone());
                }
            }
        }
        choices.insert(k.into(), json!(values));
    };
    match kind {
        Kind::Skill => {
            option("MainEffect", SKILL_MAIN_EFFECTS);
            option("SubEffect", SKILL_SUB_EFFECTS);
        }
        Kind::Ability => {
            option("Effect", ABILITY_EFFECTS);
            option("Condition", ABILITY_CONDITIONS);
            option("Attribute", &["", "0", "1", "2", "3"]);
        }
        Kind::Tactics => {
            option("Target", TARGETS);
            let mut effects = vec![];
            for d in ["BUFF", "DEBUFF"] {
                for p in BUFF_PARAMETERS {
                    effects.push(format!("{d}_{p}"));
                }
            }
            effects.extend(SPECIAL_EFFECTS.iter().map(|s| (*s).into()));
            effects.extend(
                [
                    "ON_DEFENSE_BUFF_ATK_DEF",
                    "ON_ENEMY_WIPE_RECOVER_BP",
                    "ON_BATTLE_BUFF_ATK",
                    "ON_CB_BUFF_GUILD_SCORE",
                ]
                .map(str::to_owned),
            );
            let refs: Vec<_> = effects.iter().map(String::as_str).collect();
            option("Effect", &refs);
            option("LimitType", &["", "Time", "Count"]);
            option("Talent", &["0", "1"]);
            option("EffectLevel", &["0", "1", "2", "3", "4", "5", "6", "7"]);
        }
        Kind::OfflineItem => {}
    }
    let mut out = json!({"kind":kind,"columns":kind.columns(),"default_path":crate::tool_catalog::default_master_path(name)?,"choices":Value::Object(choices),"schema_status":default,"runtime_ready":false,"dictionary_rules":rules,"dictionary_sha256":revision,"custom_effect_kinds":ext.effect_kinds});
    if kind == Kind::OfflineItem {
        out["fixed_names"] =
            json!({"1":"聖王石","2":"ゴールド","3":"騎士ポイント","4":"騎士メダル"});
    }
    Ok(out)
}
