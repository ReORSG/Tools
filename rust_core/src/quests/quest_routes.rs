//! Quest-specific editor adapter for SceneLogic S24. No Scene graph traversal,
//! button identity resolution, or generic Action registry is implemented here.
use crate::{quest, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
mod story;
pub use story::{parse_story_page, StoryChapter, StoryEpisode, StoryPage, STORY_PAGES};
const MAX_ROWS: usize = 50_000;
const STORY_RANGES: &[(&str, u64, i64, i64, i64)] = &[
    ("オルタンシア伝", 1, 111, 122, 0),
    ("オルタンシア伝", 2, 123, 134, 0),
    ("オルタンシア伝", 3, 135, 150, 0),
    ("オルタンシア伝", 3, 195, 197, 0),
    ("外伝", 1, 251, 262, 0),
    ("外伝", 2, 263, 273, 0),
    ("外伝", 3, 274, 289, 0),
    ("ゼロ", 1, 0, 15, 110000),
    ("リローデッド", 1, 16, 26, 110000),
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoryCoordinate {
    pub kind: &'static str,
    pub part: u64,
    pub incremental: String,
    pub episode: u32,
}

pub fn story_coordinate(id: u32) -> Option<StoryCoordinate> {
    for (kind, part, low, high, offset) in STORY_RANGES {
        let n = id as i64 - offset;
        let inc = n.div_euclid(100);
        let ep = n.rem_euclid(100);
        if (*low..=*high).contains(&inc) {
            return Some(StoryCoordinate {
                kind,
                part: *part,
                incremental: if *offset == 0 {
                    inc.to_string()
                } else {
                    format!("{inc:02}")
                },
                episode: ep as u32,
            });
        }
    }
    None
}
pub fn classify(id: u32) -> Option<Value> {
    let story = story_coordinate(id)?;
    Some(
        json!({"kind":story.kind,"part":story.part,"incremental":story.incremental,"episode":story.episode}),
    )
}
pub fn classify_batch(ids: &[u32]) -> Result<Value> {
    if ids.len() > MAX_ROWS {
        return Err("Quest件数が上限を超えています。".into());
    }
    Ok(json!(ids
        .iter()
        .map(|id| json!({"id":id,"story":classify(*id)}))
        .collect::<Vec<_>>()))
}

pub fn encode(rows: &Value) -> Result<String> {
    serde_json::to_string(&mapping(rows)?).map_err(|error| error.to_string())
}

pub(crate) fn editor_route_row(
    key: &str,
    id_text: &str,
    button_exists: bool,
    existing: &[(String, u32)],
    edited_index: Option<usize>,
    quest_ids: &BTreeSet<u32>,
) -> Result<u32> {
    if !button_exists {
        return Err("保存済みSceneの一意なボタン名を完全一致で指定してください。".into());
    }
    let id = crate::canonical(id_text, 0, u32::MAX as u64)
        .ok()
        .map(|id| id as u32)
        .filter(|id| quest_ids.contains(id))
        .ok_or("実在するQuestの正規10進IDを指定してください。")?;
    if existing
        .iter()
        .enumerate()
        .any(|(index, (existing, _))| Some(index) != edited_index && existing == key)
    {
        return Err("ボタンキーが登録済みです。既存対応を編集してください。".into());
    }
    Ok(id)
}

pub(crate) fn editor_import_additions(
    existing: Vec<(String, u32)>,
    imported: Vec<(String, u32)>,
    buttons: &BTreeSet<String>,
    quest_ids: &BTreeSet<u32>,
) -> Result<Vec<(String, u32)>> {
    let existing: BTreeMap<_, _> = existing.into_iter().collect();
    let mut additions = Vec::new();
    for (key, id) in imported {
        if let Some(previous) = existing.get(&key) {
            if *previous != id {
                return Err(format!("既存の対応と競合しています: {key}"));
            }
        } else {
            if !buttons.contains(&key) || !quest_ids.contains(&id) {
                return Err(format!("参照候補がありません: {key} → {id}"));
            }
            additions.push((key, id));
        }
    }
    Ok(additions)
}

pub(crate) fn editor_route_status(
    rows: &[(String, u32)],
    buttons: &BTreeSet<String>,
    quest_ids: &BTreeSet<u32>,
) -> Value {
    let used: BTreeSet<_> = rows.iter().map(|(key, _)| key.as_str()).collect();
    let unmapped = buttons
        .iter()
        .filter(|key| !used.contains(key.as_str()))
        .count();
    let issues: Vec<_> = rows
        .iter()
        .map(|(key, id)| {
            if !buttons.contains(key) {
                "missing_button"
            } else if !quest_ids.contains(id) {
                "missing_quest"
            } else {
                "resolved"
            }
        })
        .collect();
    json!({"unmapped": unmapped, "issues": issues})
}

/// Reserved dynamic route keys use the exact canonical SID of an existing story episode.
pub fn story_sid(key: &str) -> Result<Option<u32>> {
    key.strip_prefix("story/")
        .map(|sid| {
            let id = crate::canonical(sid, 0, u32::MAX as u64)? as u32;
            story_coordinate(id).ok_or_else(|| format!("{key}: 対象外のストーリーSIDです。"))?;
            Ok(id)
        })
        .transpose()
}
pub fn mapping(rows: &Value) -> Result<Value> {
    let rows = rows
        .as_array()
        .filter(|a| a.len() <= MAX_ROWS)
        .ok_or("Quest遷移辞書件数不正")?;
    let mut o = Map::new();
    for row in rows {
        let row = row
            .as_array()
            .filter(|r| r.len() == 2)
            .ok_or("Quest遷移辞書2列不正")?;
        let key = row[0]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("ボタンキー不正")?;
        let id = row[1]
            .as_u64()
            .and_then(|i| u32::try_from(i).ok())
            .ok_or("QuestID不正")?;
        if story_sid(key)?.is_some_and(|sid| sid != id) {
            return Err(format!("{key}: SIDとQuestID {id} が一致しません。"));
        }
        if o.insert(key.into(), json!(id)).is_some() {
            return Err("ボタンキー重複".into());
        }
    }
    let out = Value::Object(o);
    if serde_json::to_vec(&out).map_err(|e| e.to_string())?.len() > quest::MAX_BYTES {
        return Err("Quest遷移辞書保存上限超過".into());
    }
    Ok(out)
}
pub fn parse(raw: &[u8]) -> Result<Value> {
    let doc = quest::parse(raw)?;
    let rows: Vec<_> = doc
        .as_object()
        .ok_or("Quest遷移辞書形式不正")?
        .iter()
        .map(|(k, v)| json!([k, v]))
        .collect();
    mapping(&json!(rows))
}
pub fn import_rows(text: &str, format: &str) -> Result<Value> {
    if text.len() > quest::MAX_BYTES {
        return Err("取込容量上限超過".into());
    }
    if format == "json" {
        let v = parse(text.as_bytes())?;
        return Ok(json!(v
            .as_object()
            .ok_or("Quest遷移辞書形式不正")?
            .iter()
            .map(|(k, v)| json!([k, v]))
            .collect::<Vec<_>>()));
    }
    let delimiter = match format {
        "csv" => ',',
        "tsv" => '\t',
        _ => return Err("取込形式不正".into()),
    };
    let mut rows =
        crate::csv::parse_delimited(text, quest::MAX_BYTES, MAX_ROWS + 1, delimiter)?.into_iter();
    if !rows
        .next()
        .is_some_and(|r| r.len() == 2 && r[0] == "button_key" && r[1] == "quest_id")
    {
        return Err("CSVヘッダ不正".into());
    }
    let rows = rows
        .map(|r| {
            if r.len() != 2 {
                return Err("Quest遷移辞書列数不正".into());
            }
            Ok(json!([r[0], crate::canonical(&r[1], 0, u32::MAX as u64)?]))
        })
        .collect::<Result<Vec<_>>>()?;
    let v = json!(rows);
    mapping(&v)?;
    Ok(v)
}
/// Quest-side validation only; Scene button key uniqueness/existence is S24.
pub fn check_quest_ids(mapping: &Value, ids: &BTreeSet<u32>) -> Result<()> {
    for (k, v) in mapping.as_object().ok_or("Quest遷移辞書形式不正")? {
        if !v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .is_some_and(|id| ids.contains(&id))
        {
            return Err(format!("{k}: Quest {v}.json がありません。"));
        }
    }
    Ok(())
}
