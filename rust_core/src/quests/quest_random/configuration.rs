use crate::{Result, MAX_SAFE_COUNT};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const MAX_WAVES: u64 = 10;

const MAX_BATCH: u64 = 100;

const MAX_DROP_RULES: usize = 32;

const MAX_DROP_SLOTS: u64 = MAX_WAVES * 9 * MAX_DROP_RULES as u64;

pub(super) const STAT_FIELDS: [&str; 7] = [
    "hp", "attack", "defense", "speed", "gold", "skill1", "skill2",
];

#[derive(Clone, Debug)]
pub struct DropRule {
    pub(super) item: u32,
    pub(super) rate: (u64, u64),
    pub(super) count: (u64, u64),
}

#[derive(Clone, Debug)]
pub struct Config {
    pub(super) waves: u64,
    pub(super) quests: u64,
    pub(super) mode: String,
    pub(super) count: (u64, u64),
    pub(super) seed: u32,
    pub(super) slots: Vec<u32>,
    pub(super) enemy_attributes: BTreeMap<u32, u32>,
    pub(super) attributes: Vec<u32>,
    pub(super) ranges: BTreeMap<String, (u64, u64)>,
    pub(super) steps: BTreeMap<String, u64>,
    pub(super) skill_pools: [Vec<u32>; 2],
    pub(super) enemies: Vec<u32>,
    pub(super) drop_rules: Vec<DropRule>,
    pub(super) drop_count: (u64, u64),
    pub(super) clear_rewards: Value,
    pub(super) objecttype: u32,
    pub(super) animationeffect: i32,
    pub(super) bosstype: u32,
}

fn n(v: &Value, min: u64, max: u64) -> Result<u64> {
    v.as_u64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("整数範囲不正: {min}～{max}"))
}

fn range(v: &Value, min: u64, max: u64) -> Result<(u64, u64)> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("範囲は2整数です")?;
    let lo = n(&a[0], min, max)?;
    Ok((lo, n(&a[1], lo, max)?))
}

fn selection(v: &Value, min: u64, max: u64, limit: usize) -> Result<Vec<u32>> {
    let a = v
        .as_array()
        .filter(|a| a.len() <= limit)
        .ok_or("選択配列不正")?;
    let mut set = BTreeSet::new();
    for val in a {
        if !set.insert(n(val, min, max)? as u32) {
            return Err("選択IDの重複".into());
        }
    }
    Ok(set.into_iter().collect())
}

fn skill_choices(
    raw: &Value,
    ranges: &BTreeMap<String, (u64, u64)>,
    master: &BTreeSet<u32>,
    verify: bool,
    legacy: bool,
) -> Result<[Vec<u32>; 2]> {
    let mut pools = [Vec::new(), Vec::new()];
    let choices = raw.get("skill_choices");
    if choices.is_some_and(|v| v.as_object().is_none_or(|o| o.len() != 2)) {
        return Err("スキル候補の形式が不正です。".into());
    }
    for (pool, key) in pools.iter_mut().zip(["skill1", "skill2"]) {
        if let Some(choices) = choices {
            *pool = selection(&choices[key], 0, u64::from(u32::MAX - 1), 20_000)?;
        } else {
            let (low, high) = ranges[key];
            if !legacy && low != high {
                return Err(
                    "Skill1・UFの範囲指定は使用できません。候補を選び直してください。".into(),
                );
            }
            pool.push(low as u32);
        }
        if pool.is_empty() {
            return Err(
                "スキル候補を選択してください。使用しない場合は「なし」を選択してください。".into(),
            );
        }
        if let Some(id) = pool
            .iter()
            .find(|id| verify && **id != 0 && !master.contains(id))
        {
            return Err(format!("スキルマスターにID {id} がありません。"));
        }
    }
    if let [second] = pools[1].as_slice() {
        let second = *second;
        pools[0].retain(|id| second == 0 || *id != second);
    }
    if !legacy && pools[0].is_empty() {
        return Err("Skill1とUFに同じスキルだけを指定することはできません。".into());
    }
    Ok(pools)
}

fn ticks(v: &Value) -> Result<u64> {
    let d = crate::decimal::Decimal::from_value(v)?;
    if !d.clone().shift(-2)?.at_most_one() {
        return Err("Drop重み範囲不正".into());
    }
    d.shift(2)?
        .plain()?
        .parse::<u64>()
        .map_err(|_| "Drop重みは0.01%単位です".into())
}

/// Metadata lists are authoritative; all runtime Scene/asset scanning stays outside.
pub fn prepare(
    raw: &Value,
    enemy_ids: &BTreeSet<u32>,
    skill_ids: &BTreeSet<u32>,
    item_ids: &BTreeSet<u32>,
) -> Result<Config> {
    prepare_inner(raw, enemy_ids, skill_ids, item_ids, true, false)
}

pub fn validate_conditions(raw: &Value, legacy: bool) -> Result<()> {
    prepare_inner(
        raw,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &BTreeSet::new(),
        false,
        legacy,
    )
    .map(|_| ())
}

fn prepare_inner(
    raw: &Value,
    enemy_ids: &BTreeSet<u32>,
    skill_ids: &BTreeSet<u32>,
    item_ids: &BTreeSet<u32>,
    verify: bool,
    legacy: bool,
) -> Result<Config> {
    let o = raw.as_object().ok_or("生成条件不正")?;
    if enemy_ids.len() > 20_000 {
        return Err("Enemy素材件数上限超過".into());
    }
    let allowed = [
        "wave_count",
        "quest_count",
        "mode",
        "min_count",
        "max_count",
        "enemy_ids",
        "enemy_attributes",
        "ranges",
        "steps",
        "skill_choices",
        "attributes",
        "seed",
        "slots",
        "drop_rules",
        "drop_count",
        "item_master_path",
        "objecttype",
        "animationeffect",
        "bosstype",
        "clear_rewards",
    ];
    if o.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err("生成条件に未対応項目があります".into());
    }
    let waves = n(&raw["wave_count"], 1, MAX_WAVES)?;
    let quests = n(&raw["quest_count"], 1, MAX_BATCH)?;
    let mode = raw["mode"]
        .as_str()
        .filter(|m| ["fixed", "auto"].contains(m))
        .ok_or("配置方式不正")?
        .to_owned();
    let lo = n(&raw["min_count"], 1, 9)?;
    let count = (lo, n(&raw["max_count"], lo, 9)?);
    let seed = n(&raw["seed"], 0, u32::MAX as u64)? as u32;
    let slots = if let Some(v) = raw.get("slots") {
        selection(v, 1, 9, 9)?
    } else {
        (1..=9).collect()
    };
    if slots.is_empty() || (mode == "fixed" && count.1 > slots.len() as u64) {
        return Err("配置マス数不正".into());
    }
    let attributes = selection(&raw["attributes"], 0, 3, 4)?;
    let rs = raw["ranges"]
        .as_object()
        .filter(|r| {
            r.len()
                == if raw.get("skill_choices").is_some() {
                    5
                } else {
                    STAT_FIELDS.len()
                }
        })
        .ok_or("ステータス範囲不正")?;
    let mut ranges = BTreeMap::new();
    for field in STAT_FIELDS {
        if raw.get("skill_choices").is_some() && matches!(field, "skill1" | "skill2") {
            ranges.insert(field.to_owned(), (0, 0));
            continue;
        }
        if field == "speed"
            && rs
                .get("speed")
                .is_some_and(|v| v[0].as_u64() > v[1].as_u64())
        {
            return Err("最小速度が最大速度より速くなっています。".into());
        }
        ranges.insert(
            field.to_owned(),
            range(
                rs.get(field).ok_or("ステータス範囲不足")?,
                0,
                if field == "speed" {
                    32
                } else {
                    u32::MAX as u64
                },
            )?,
        );
    }
    let mut steps = BTreeMap::new();
    if let Some(values) = raw.get("steps") {
        for (field, step) in values.as_object().ok_or("刻み幅の形式が不正です。")? {
            if !matches!(field.as_str(), "hp" | "attack" | "defense") {
                return Err(format!("{field}には刻み幅を指定できません。"));
            }
            steps.insert(field.clone(), n(step, 1, u32::MAX as u64)?);
        }
    }
    let skill_pools = skill_choices(raw, &ranges, skill_ids, verify, legacy)?;
    let enemies: Vec<u32> = if raw["enemy_ids"].is_null() {
        enemy_ids.iter().copied().collect()
    } else {
        let e = selection(&raw["enemy_ids"], 0, u32::MAX as u64, 20_000)?;
        if e.is_empty() {
            enemy_ids.iter().copied().collect()
        } else {
            e
        }
    };
    if verify && (enemies.is_empty() || enemies.iter().any(|e| !enemy_ids.contains(e))) {
        return Err("Enemy素材参照不正".into());
    }
    let mut enemy_attributes = BTreeMap::new();
    if let Some(assignments) = raw.get("enemy_attributes") {
        for (key, value) in assignments
            .as_object()
            .ok_or("敵ごとの属性指定が不正です")?
        {
            let id = crate::canonical(key, 0, u32::MAX as u64)? as u32;
            if raw["enemy_ids"].as_array().is_none_or(Vec::is_empty)
                || enemies.binary_search(&id).is_err()
            {
                return Err(format!("属性を指定した敵 {id} が候補に含まれていません"));
            }
            enemy_attributes.insert(id, n(value, 0, 3)? as u32);
        }
    }
    if attributes.is_empty() && (enemies.is_empty() || enemy_attributes.len() != enemies.len()) {
        return Err("属性が未指定の敵に使う抽選候補を選んでください".into());
    }
    let objecttype = if !verify && raw["objecttype"].is_null() {
        0
    } else {
        n(&raw["objecttype"], 0, 2).map_err(|error| format!("objecttype: {error}"))? as u32
    };
    let animationeffect = if let Some(v) = raw.get("animationeffect") {
        v.as_i64()
            .and_then(|i| i32::try_from(i).ok())
            .ok_or("animationeffect不正")?
    } else {
        0
    };
    let bosstype = if let Some(v) = raw.get("bosstype") {
        n(v, 0, 3)? as u32
    } else {
        0
    };
    if verify && bosstype > 0 && count.1 > 1 {
        return Err("Boss count must be at most one per Wave".into());
    }
    if verify && objecttype != 0 && count.1 > 1 {
        return Err("宝箱は最大1体です".into());
    }
    let empty = vec![];
    let rules = raw
        .get("drop_rules")
        .map(|v| v.as_array().ok_or("Drop設定不正"))
        .transpose()?
        .unwrap_or(&empty);
    if rules.len() > MAX_DROP_RULES {
        return Err("Drop候補数上限超過".into());
    }
    let drop_count = if let Some(v) = raw.get("drop_count") {
        range(v, 0, MAX_DROP_SLOTS)?
    } else {
        (0, 0)
    };
    if rules.is_empty() && drop_count.1 > 0 {
        return Err("Drop候補が必要".into());
    }
    let mut seen = BTreeSet::new();
    let mut drop_rules = vec![];
    for rule in rules {
        if rule.as_object().is_none_or(|o| o.len() != 3) {
            return Err("Drop候補形式不正".into());
        }
        let item = n(
            &rule["item_id"],
            if legacy && !verify { 0 } else { 1 },
            u32::MAX as u64,
        )? as u32;
        if !seen.insert(item) || (verify && !item_ids.contains(&item)) {
            return Err("アイテムCSVに存在しないItem IDまたは重複".into());
        }
        let a = rule["probability_percent"]
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or("重み範囲不正")?;
        let rate = (ticks(&a[0])?, ticks(&a[1])?);
        if rate.0 > rate.1 {
            return Err("重み範囲不正".into());
        }
        drop_rules.push(DropRule {
            item,
            rate,
            count: range(&rule["count"], 1, MAX_SAFE_COUNT)?,
        });
    }
    if verify && bosstype > 0 && !drop_rules.iter().any(|r| r.rate.1 > 0) {
        return Err("ボスには正のDrop候補が必要".into());
    }
    let clear_rewards = raw
        .get("clear_rewards")
        .cloned()
        .unwrap_or_else(|| json!([]));
    for row in clear_rewards.as_array().ok_or("clear_rewards形式不正")? {
        let item = n(&row["item_id"], 1, u32::MAX as u64)? as u32;
        if row.as_object().is_none_or(|o| o.len() != 2) || (verify && !item_ids.contains(&item)) {
            return Err("初回報酬のItemID不正".into());
        }
        n(&row["count"], 1, MAX_SAFE_COUNT)?;
    }
    if let Some(path) = raw.get("item_master_path").filter(|x| !x.is_null()) {
        let path = path.as_str().ok_or("アイテムCSVのパス不正")?;
        if !path.is_empty()
            && path != crate::tool_catalog::OFFLINE_ITEM_PATH
            && (!legacy || verify || !crate::tool_catalog::relative_path(path))
        {
            return Err("アイテムCSVは正規パスを指定してください".into());
        }
    }
    Ok(Config {
        waves,
        quests,
        mode,
        count,
        seed,
        slots,
        attributes,
        enemy_attributes,
        ranges,
        steps,
        skill_pools,
        enemies,
        drop_rules,
        drop_count,
        clear_rewards,
        objecttype,
        animationeffect,
        bosstype,
    })
}
