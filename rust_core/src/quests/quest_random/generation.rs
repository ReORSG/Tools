use super::configuration::{Config, STAT_FIELDS};
use super::sampling::PythonRandom;
use crate::{quest, Result};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub fn generate(config: &Config, index: u32) -> Result<Value> {
    if index as u64 >= config.quests {
        return Err("生成index範囲外".into());
    }
    let mut rng = PythonRandom::new(((config.seed as u64) << 32) | index as u64);
    let mut doc = Map::new();
    doc.insert("ap_cost".into(), json!(crate::quest::DEFAULT_AP_COST));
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
            let (min, max) = config.ranges[f];
            let step = config.steps.get(f).copied().unwrap_or(1);
            // 候補値 = 最小値 + 刻み幅 × 整数 [0, floor((最大値 − 最小値) / 刻み幅)]。
            let value = min + step * rng.randint((0, (max - min) / step));
            s.insert(f.into(), json!(value));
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
        let attribute = config
            .enemy_attributes
            .get(&enemy)
            .copied()
            .unwrap_or_else(|| rng.choice(&config.attributes));
        s.insert("attribute".into(), json!(attribute));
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
