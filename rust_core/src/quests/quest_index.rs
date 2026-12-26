//! Metadata-only index/reorder plan. File backups, revisions and writes are host responsibilities.
use crate::{canonical, quest, resource::valid_digest, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const MAX_FILES: usize = 50_000;
pub const MAX_TITLE_LENGTH: usize = 80;
const QUEST_FOLDER: &str = "out/quest";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Serialize)]
pub struct ReorderPlan {
    pub mappings: BTreeMap<String, String>,
    pub titles: BTreeMap<String, String>,
    pub changed: bool,
}

pub fn reorder_output(plan: ReorderPlan) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    let mut titles = plan.titles.iter().collect::<Vec<_>>();
    titles.sort_by_key(|(id, _)| id.parse::<u32>().unwrap_or(u32::MAX));
    let names: Map<String, Value> = titles
        .into_iter()
        .map(|(id, title)| (id.clone(), json!(title)))
        .collect();
    let content = title_content(&names)?;
    let drafts: BTreeMap<_, _> = plan
        .mappings
        .keys()
        .map(|old| {
            Ok((
                old.clone(),
                format!("out/{}", crate::drafts::name("quest", old)?),
            ))
        })
        .collect::<Result<_>>()?;
    Ok(
        json!({"mappings":plan.mappings,"titles":plan.titles,"changed":plan.changed,"content":content,"draft_paths":drafts}),
    )
}
pub fn parse_file_name(name: &str) -> Option<u32> {
    name.strip_suffix(".json")
        .and_then(|s| canonical(s, 0, u32::MAX as u64).ok())
        .map(|n| n as u32)
}
pub fn validate_title(value: &str) -> Result<String> {
    let s = value.trim();
    if s.chars().count() > MAX_TITLE_LENGTH || s.chars().any(|c| (c as u32) < 32 || c as u32 == 127)
    {
        return Err("表示名は改行なし80文字以内です".into());
    }
    Ok(s.to_owned())
}
pub fn next_id(entries: &[FileEntry]) -> Option<u32> {
    entries
        .iter()
        .map(|f| f.id)
        .max()
        .map_or(Some(1), |id| id.checked_add(1))
}
pub fn reorder(
    entries: &[FileEntry],
    titles: &BTreeMap<String, String>,
    ordered_paths: &[String],
    locked: bool,
) -> Result<ReorderPlan> {
    if entries.len() > MAX_FILES || entries.len() != ordered_paths.len() {
        return Err("Quest一覧件数が一致しません".into());
    }
    let mut original = BTreeMap::new();
    for f in entries {
        if f.path != format!("{QUEST_FOLDER}/{}.json", f.id)
            || f.size > quest::MAX_BYTES as u64
            || !valid_digest(&f.sha256)
            || original.insert(f.path.clone(), f.id).is_some()
        {
            return Err("Quest一覧メタデータ不正".into());
        }
    }
    let mut seen = BTreeSet::new();
    let mut mappings = BTreeMap::new();
    let mut new_titles = BTreeMap::new();
    for (i, path) in ordered_paths.iter().enumerate() {
        let id = original.get(path).ok_or("Quest一覧不一致")?;
        if !seen.insert(path) {
            return Err("Quest並べ替えの重複".into());
        }
        let new_id = i + 1;
        mappings.insert(path.clone(), format!("{QUEST_FOLDER}/{new_id}.json"));
        if let Some(title) = titles.get(&id.to_string()) {
            let title = validate_title(title)?;
            if !title.is_empty() {
                new_titles.insert(new_id.to_string(), title);
            }
        }
    }
    let changed = mappings.iter().any(|(a, b)| a != b) || &new_titles != titles;
    if changed && locked {
        return Err("Quest遷移辞書登録済みまたは確認不能のため再採番できません".into());
    }
    Ok(ReorderPlan {
        mappings,
        titles: new_titles,
        changed,
    })
}

/// Index fingerprint includes file bytes' hashes and editor title catalog.
pub fn index(
    entries: &[FileEntry],
    titles: &serde_json::Map<String, serde_json::Value>,
    unmanaged: &[String],
    locked: bool,
) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    if entries.len() > MAX_FILES {
        return Err("Questファイル上限超過".into());
    }
    let mut files = entries.to_vec();
    files.sort_by_key(|f| f.id);
    let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
    reorder(&files, &BTreeMap::new(), &paths, false)?;
    let mut names = Map::new();
    for (k, v) in titles {
        crate::unsigned(k, 0, u32::MAX as u64)?;
        names.insert(
            k.clone(),
            json!(validate_title(v.as_str().ok_or("表示名不正")?)?),
        );
    }
    let rows:Vec<_>=files.iter().map(|f|json!({"id":f.id,"path":f.path,"size":f.size,"sha256":f.sha256,"title":names.get(&f.id.to_string()).and_then(Value::as_str).unwrap_or("")})).collect();
    let payload =
        serde_json::to_vec(&json!({"files":rows,"titles":names})).map_err(|e| e.to_string())?;
    let mut skipped = unmanaged.to_vec();
    skipped.sort();
    Ok(
        json!({"items":rows,"files":rows,"next_id":next_id(&files),"revision":crate::resource::sha256(&payload),"unmanaged_files":skipped,"reorder_locked":locked}),
    )
}
/// Parse titles preserving source insertion order for Python revision parity.
pub fn titles(raw: Option<&[u8]>) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    let Some(raw) = raw else {
        return Ok(json!({}));
    };
    let doc = crate::json::parse(raw, quest::MAX_BYTES)?;
    if doc["schema_version"].as_u64() != Some(1) {
        return Err("表示名ファイル不正".into());
    }
    let mut out = Map::new();
    for (k, v) in doc["titles"].as_object().ok_or("表示名形式不正")? {
        crate::unsigned(k, 0, u32::MAX as u64)?;
        out.insert(
            k.clone(),
            json!(validate_title(v.as_str().ok_or("表示名不正")?)?),
        );
    }
    Ok(Value::Object(out))
}
pub fn title_plan(
    entries: &[FileEntry],
    titles: &serde_json::Map<String, serde_json::Value>,
    unmanaged: &[String],
    locked: bool,
    id: u32,
    title: &str,
    revision: &str,
) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    if index(entries, titles, unmanaged, locked)?["revision"] != revision
        || !entries.iter().any(|f| f.id == id)
    {
        return Err("Quest一覧が変更されたかIDがありません".into());
    }
    let mut titles = titles.clone();
    let t = validate_title(title)?;
    if t.is_empty() {
        titles.remove(&id.to_string());
    } else {
        titles.insert(id.to_string(), json!(t));
    }
    let mut sorted: Vec<_> = titles.iter().collect();
    sorted.sort_by_key(|(k, _)| k.parse::<u32>().unwrap_or(u32::MAX));
    let names: Map<String, Value> = sorted
        .into_iter()
        .map(|(k, v)| (k.clone(), json!(v)))
        .collect();
    let content = title_content(&names)?;
    Ok(json!({"titles":names,"content":content,"index":index(entries,&names,unmanaged,locked)?}))
}

fn title_content(names: &serde_json::Map<String, serde_json::Value>) -> Result<String> {
    let content = serde_json::to_string(&serde_json::json!({"schema_version":1,"titles":names}))
        .map_err(|e| e.to_string())?;
    if content.len() > quest::MAX_BYTES {
        return Err("表示名ファイル上限超過".into());
    }
    Ok(content)
}
