use super::configuration::prepare;
use super::generation::{generate, generate_all};
use crate::{quest, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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
