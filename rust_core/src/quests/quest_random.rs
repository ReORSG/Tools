//! Quest generator: editor-only deterministic draws, never runtime battle/gacha.
//! CPython 3.x MT19937 integer-seed / getrandbits / randbelow / sample algorithm.
use crate::{quest, Result, MAX_SAFE_COUNT};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
const MAX_WAVES: u64 = 10;
const MAX_BATCH: u64 = 100;
const MAX_DROP_RULES: usize = 32;
const MAX_DROP_SLOTS: u64 = MAX_WAVES * 9 * MAX_DROP_RULES as u64;
const STAT_FIELDS: [&str; 7] = [
    "hp", "attack", "defense", "speed", "gold", "skill1", "skill2",
];
const N: usize = 624;
const M: usize = 397;
struct PythonRandom {
    mt: [u32; N],
    index: usize,
}
impl PythonRandom {
    fn new(seed: u64) -> Self {
        let mut r = Self {
            mt: [0; N],
            index: N,
        };
        r.mt[0] = 19650218;
        for i in 1..N {
            r.mt[i] = 1812433253u32
                .wrapping_mul(r.mt[i - 1] ^ (r.mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        let words = [seed as u32, (seed >> 32) as u32];
        let len = if words[1] == 0 { 1 } else { 2 };
        let (mut i, mut j) = (1, 0);
        for _ in 0..N.max(len) {
            r.mt[i] = (r.mt[i] ^ (r.mt[i - 1] ^ (r.mt[i - 1] >> 30)).wrapping_mul(1664525))
                .wrapping_add(words[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                r.mt[0] = r.mt[N - 1];
                i = 1;
            }
            if j >= len {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            r.mt[i] = (r.mt[i] ^ (r.mt[i - 1] ^ (r.mt[i - 1] >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                r.mt[0] = r.mt[N - 1];
                i = 1;
            }
        }
        r.mt[0] = 0x80000000;
        r
    }
    fn next(&mut self) -> u32 {
        if self.index >= N {
            for i in 0..N {
                let y = (self.mt[i] & 0x80000000) | (self.mt[(i + 1) % N] & 0x7fffffff);
                self.mt[i] =
                    self.mt[(i + M) % N] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^ (y >> 18)
    }
    fn bits(&mut self, k: u32) -> u64 {
        if k <= 32 {
            (self.next() >> (32 - k)) as u64
        } else {
            let low = self.next() as u64;
            let high = (self.next() >> (64 - k)) as u64;
            low | (high << 32)
        }
    }
    fn below(&mut self, n: u64) -> u64 {
        let k = 64 - n.leading_zeros();
        loop {
            let v = self.bits(k);
            if v < n {
                return v;
            }
        }
    }
    fn randint(&mut self, p: (u64, u64)) -> u64 {
        p.0 + self.below(p.1 - p.0 + 1)
    }
    fn choice<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as u64) as usize]
    }
    fn sample<T: Copy>(&mut self, values: &[T], k: usize) -> Result<Vec<T>> {
        if k > values.len() {
            return Err("サンプルの件数が候補数を超えています".into());
        }
        let n = values.len();
        let mut set_size = 21;
        if k > 5 {
            let mut pow = 1;
            while pow < k * 3 {
                pow *= 4;
            }
            set_size += pow;
        }
        let mut out = Vec::with_capacity(k);
        if n <= set_size {
            let mut pool = values.to_vec();
            for i in 0..k {
                let j = self.below((n - i) as u64) as usize;
                out.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut selected = BTreeSet::new();
            for _ in 0..k {
                let mut j = self.below(n as u64) as usize;
                while !selected.insert(j) {
                    j = self.below(n as u64) as usize;
                }
                out.push(values[j]);
            }
        }
        Ok(out)
    }
}
#[derive(Clone, Debug)]
pub struct DropRule {
    item: u32,
    rate: (u64, u64),
    count: (u64, u64),
}
#[derive(Clone, Debug)]
pub struct Config {
    waves: u64,
    quests: u64,
    mode: String,
    count: (u64, u64),
    seed: u32,
    slots: Vec<u32>,
    attributes: Vec<u32>,
    ranges: BTreeMap<String, (u64, u64)>,
    skill_pools: [Vec<u32>; 2],
    enemies: Vec<u32>,
    drop_rules: Vec<DropRule>,
    drop_count: (u64, u64),
    clear_rewards: Value,
    objecttype: u32,
    animationeffect: i32,
    bosstype: u32,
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
        "ranges",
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
    if attributes.is_empty() {
        return Err("属性が必要".into());
    }
    let rs = raw["ranges"]
        .as_object()
        .filter(|r| r.len() == STAT_FIELDS.len())
        .ok_or("ステータス範囲不正")?;
    let mut ranges = BTreeMap::new();
    for field in STAT_FIELDS {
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
    let mut skills = skill_ids.clone();
    skills.insert(0);
    let mut skill_pools: [Vec<u32>; 2] = ["skill1", "skill2"].map(|k| {
        skills
            .iter()
            .copied()
            .filter(|x| {
                let (a, b) = ranges[k];
                (a..=b).contains(&(*x as u64))
            })
            .collect()
    });
    if verify && (skill_pools[0].is_empty() || skill_pools[1].is_empty()) {
        return Err("Skill ID候補なし".into());
    }
    if skill_pools[1].len() == 1 && skill_pools[1][0] != 0 {
        let second = skill_pools[1][0];
        skill_pools[0].retain(|x| *x != second);
    }
    if verify && skill_pools[0].is_empty() {
        return Err("有効なSkill組み合わせがありません".into());
    }
    let (a, b) = (ranges["skill1"], ranges["skill2"]);
    if !legacy && a.0 == a.1 && a == b && a.0 != 0 {
        return Err("有効なSkill組み合わせがありません".into());
    }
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
        ranges,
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
pub fn generate(config: &Config, index: u32) -> Result<Value> {
    if index as u64 >= config.quests {
        return Err("生成index範囲外".into());
    }
    let mut rng = PythonRandom::new(((config.seed as u64) << 32) | index as u64);
    let mut doc = Map::new();
    doc.insert("clear_rewards".into(), config.clear_rewards.clone());
    let mut used = BTreeSet::new();
    let mut placements = Vec::<(String, String)>::new();
    for w in 1..=config.waves {
        let wave = format!("wave{w}");
        let count = rng.randint(config.count) as usize;
        let placement = if config.mode == "fixed" {
            let mut slots = Map::new();
            let mut selected = rng.sample(&config.slots, count)?;
            selected.sort_unstable();
            for slot in selected {
                let enemy = rng.choice(&config.enemies);
                used.insert(enemy);
                let key = slot.to_string();
                placements.push((wave.clone(), key.clone()));
                slots.insert(
                    key,
                    json!({"id":enemy,"multi":[],"drop":{},"bosstype":config.bosstype}),
                );
            }
            json!({"mode":"fixed","slots":slots})
        } else {
            let selected = rng.sample(&config.enemies, count.min(config.enemies.len()))?;
            let mut candidates = Vec::new();
            for enemy in selected {
                used.insert(enemy);
                placements.push((wave.clone(), candidates.len().to_string()));
                candidates.push(json!({"id":enemy,"drop":{},"bosstype":config.bosstype}));
            }
            json!({"mode":"auto","min_count":config.count.0,"max_count":config.count.1,"candidates":candidates})
        };
        doc.insert(wave, json!({"placement":placement}));
    }
    let mut statuses = Map::new();
    for enemy in used {
        let mut s = Map::new();
        for f in STAT_FIELDS {
            s.insert(f.into(), json!(rng.randint(config.ranges[f])));
        }
        if config.skill_pools[0] != [0] || config.skill_pools[1] != [0] {
            let a = rng.choice(&config.skill_pools[0]);
            let b = config.skill_pools[1]
                .iter()
                .copied()
                .filter(|x| *x == 0 || *x != a)
                .collect::<Vec<_>>();
            if b.is_empty() {
                return Err("有効なSkill組み合わせがありません".into());
            }
            s.insert("skill1".into(), json!(a));
            s.insert("skill2".into(), json!(rng.choice(&b)));
        }
        s.insert("attribute".into(), json!(rng.choice(&config.attributes)));
        s.insert("objecttype".into(), json!(config.objecttype));
        s.insert("animationeffect".into(), json!(config.animationeffect));
        statuses.insert(enemy.to_string(), Value::Object(s));
    }
    doc.insert("enemy_status".into(), Value::Object(statuses));
    let mut doc = Value::Object(doc);
    if !config.drop_rules.is_empty() {
        let k = rng.randint(config.drop_count) as usize;
        let rules = config.drop_rules.len();
        let capacity = placements.len() * rules;
        if k > capacity {
            return Err("Drop配置先不足".into());
        }
        let mut mandatory = Vec::new();
        if config.bosstype > 0 {
            let positive = config
                .drop_rules
                .iter()
                .enumerate()
                .filter(|(_, r)| r.rate.1 > 0)
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            if k < placements.len() || positive.is_empty() {
                return Err("ボス全配置に正のDropが必要".into());
            }
            for i in 0..placements.len() {
                mandatory.push(i * rules + rng.choice(&positive));
            }
        }
        let must = mandatory.iter().copied().collect::<BTreeSet<_>>();
        let remaining = (0..capacity)
            .filter(|i| !must.contains(i))
            .collect::<Vec<_>>();
        let mut selected = mandatory;
        let rest = k - selected.len();
        selected.extend(rng.sample(&remaining, rest)?);
        for i in selected {
            let (w, p) = &placements[i / rules];
            let rule = &config.drop_rules[i % rules];
            let lo = if must.contains(&i) {
                rule.rate.0.max(1)
            } else {
                rule.rate.0
            };
            let probability = rng.randint((lo, rule.rate.1)) as f64 / 10000.0;
            let count = rng.randint(rule.count);
            let placement = &mut doc[w]["placement"];
            let e = if config.mode == "fixed" {
                &mut placement["slots"][p]
            } else {
                let ix = p.parse::<usize>().map_err(|_| "候補index不正")?;
                &mut placement["candidates"][ix]
            };
            e["drop"][rule.item.to_string()] = json!({"probability":probability,"count":count});
        }
    }
    if let Some(f) = quest::validate(&doc).first() {
        return Err(format!("生成結果不正: {}", f.message));
    }
    Ok(doc)
}
pub fn generate_all(config: &Config) -> Result<Vec<Value>> {
    (0..config.quests as u32)
        .map(|i| generate(config, i))
        .collect()
}

/// Pure preview/create plan. Host supplies fresh index revision and current item names.
pub fn plan(
    raw: &Value,
    entries: &[crate::quest_index::FileEntry],
    revision: &str,
    enemy_ids: &BTreeSet<u32>,
    skill_ids: &BTreeSet<u32>,
    items: &BTreeMap<String, String>,
    confirm: Option<(&str, &str)>,
) -> Result<Value> {
    let item_ids = items
        .keys()
        .map(|k| crate::canonical(k, 1, u32::MAX as u64).map(|x| x as u32))
        .collect::<Result<BTreeSet<_>>>()?;
    let cfg = prepare(raw, enemy_ids, skill_ids, &item_ids)?;
    if entries.len() + cfg.quests as usize > crate::quest_index::MAX_FILES {
        return Err("Quest件数上限超過".into());
    }
    let first = crate::quest_index::next_id(entries).ok_or("QuestID上限超過")?;
    let last = first
        .checked_add(cfg.quests as u32 - 1)
        .ok_or("QuestID上限超過")?;
    let path = raw["item_master_path"].as_str().unwrap_or("");
    let master_revision = if path.is_empty()
        && cfg.drop_rules.is_empty()
        && cfg.clear_rewards.as_array().is_some_and(Vec::is_empty)
    {
        String::new()
    } else {
        let repr = items
            .iter()
            .map(|(k, v)| {
                format!(
                    "({}, {})",
                    crate::tool_catalog::python_repr(k),
                    crate::tool_catalog::python_repr(v)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        crate::resource::sha256(format!("[{repr}]").as_bytes())
    };
    let pool = cfg
        .enemies
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let pool_revision = crate::resource::sha256(
        format!("{pool}\n{path}\n{master_revision}\n{:?}", cfg.skill_pools).as_bytes(),
    );
    let paths = (first..=last)
        .map(|n| format!("out/quest/{n}.json"))
        .collect::<Vec<_>>();
    if let Some((rev, pool_rev)) = confirm {
        if rev != revision || pool_rev != pool_revision {
            return Err("生成条件またはQuest一覧が変更されました".into());
        }
        let docs = generate_all(&cfg)?;
        let outputs = paths
            .iter()
            .zip(docs.iter())
            .map(|(p, d)| Ok((p.clone(), quest::serialize(d)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        return Ok(
            json!({"paths":paths,"outputs":outputs,"revision":revision,"pool_revision":pool_revision}),
        );
    }
    let document = generate(&cfg, 0)?;
    if cfg.bosstype > 0 {
        for i in 1..cfg.quests as u32 {
            generate(&cfg, i)?;
        }
    }
    let mut waves = vec![];
    let mut drop_count = 0;
    for w in 1..=cfg.waves {
        let p = &document[format!("wave{w}")]["placement"];
        let mut enemies = vec![];
        if let Some(slots) = p["slots"].as_object() {
            for (slot, e) in slots {
                drop_count += e["drop"].as_object().map_or(0, Map::len);
                enemies.push(json!({"slot":slot.parse::<u32>().map_err(|_|"slot不正")?,"id":e["id"],"drop":e["drop"],"bosstype":e["bosstype"]}));
            }
        } else if let Some(a) = p["candidates"].as_array() {
            for e in a {
                drop_count += e["drop"].as_object().map_or(0, Map::len);
                enemies.push(json!({"id":e["id"],"drop":e["drop"],"bosstype":e["bosstype"]}));
            }
        }
        waves.push(json!({"wave":w,"enemies":enemies}));
    }
    Ok(
        json!({"document":document,"revision":revision,"paths":paths,"waves":waves,"enemy_pool_count":cfg.enemies.len(),"unique_enemy_count":document["enemy_status"].as_object().map_or(0,Map::len),"drop_entry_count":drop_count,"pool_revision":pool_revision}),
    )
}
