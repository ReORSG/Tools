use crate::Editor;
use std::path::Path;
use tools_core::{character, csv, effect_dictionary, masters, tool_catalog};
use tools_platform::{path, read};

pub fn kind(editor: Editor) -> Option<masters::Kind> {
    match editor {
        Editor::Skill => Some(masters::Kind::Skill),
        Editor::Ability => Some(masters::Kind::Ability),
        Editor::Tactics => Some(masters::Kind::Tactics),
        Editor::OfflineItem => Some(masters::Kind::OfflineItem),
        _ => None,
    }
}

pub fn name(editor: Editor) -> Option<&'static str> {
    match editor {
        Editor::Character => Some("character"),
        Editor::Skill => Some("skill"),
        Editor::Ability => Some("ability"),
        Editor::Tactics => Some("tactics"),
        Editor::OfflineItem => Some("offline_item"),
        _ => None,
    }
}

pub fn columns(editor: Editor) -> Option<&'static [&'static str]> {
    if editor == Editor::Character {
        Some(&character::COLUMNS)
    } else {
        kind(editor).map(masters::Kind::columns)
    }
}

pub fn rows(editor: Editor, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    if editor == Editor::Character {
        character::parse_csv(bytes)
    } else {
        masters::parse_csv(kind(editor).ok_or("Invalid Master kind")?, bytes)
    }
}

fn optional_read(root: &Path, file: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
    let target = path::resolve(root, file, false).map_err(|e| e.to_string())?;
    if !target.exists() {
        return Ok(None);
    }
    read::read_at(root, file, limit)
        .map(Some)
        .map_err(|e| e.to_string())
}

pub fn editor_metadata(root: &Path, editor: Editor) -> Result<serde_json::Value, String> {
    let kind = kind(editor).ok_or("Invalid Master type")?;
    let data = effect_dictionary::load(
        optional_read(
            root,
            "out/config/master_effect_dictionary.json",
            1024 * 1024,
        )?
        .as_deref(),
    )?;
    let rules = if kind == masters::Kind::OfflineItem {
        Vec::new()
    } else {
        serde_json::from_value(data["rules"][name(editor).ok_or("Invalid Master type")?].clone())
            .map_err(|e| e.to_string())?
    };
    masters::metadata(kind, &rules, data["sha256"].as_str())
}

pub fn character_collections(root: &Path) -> serde_json::Value {
    let mut collections = serde_json::json!({});
    for group in ["CUT", "STICK", "HIT", "SHOOT"] {
        collections[group] = read_collection(root, group);
    }
    collections
}

fn read_collection(root: &Path, key: &str) -> serde_json::Value {
    let file = format!("assets/memorial/json/collection/{key}.json");
    read::read_at(root, &file, read::MAX_READ)
        .ok()
        .and_then(|raw| tools_core::json::parse(&raw, read::MAX_READ).ok())
        .unwrap_or_default()
}

pub fn load_character_records(root: &Path, ids: &[u32], collections: &mut serde_json::Value) {
    for base in character::collection_groups(ids).keys() {
        let key = base.to_string();
        if collections.get(&key).is_none() {
            let record = read_collection(root, &key);
            collections[&key] = serde_json::json!({
                "name": record["name"],
                "charaNo": record["charaNo"],
            });
        }
    }
}

fn reference_ids(
    root: &Path,
    kind: masters::Kind,
    paths: &[&str],
) -> Result<Option<std::collections::BTreeSet<u32>>, String> {
    for file in paths {
        if let Some(bytes) = optional_read(root, file, csv::MAX_BYTES)? {
            return masters::reference_ids(
                kind,
                &csv::decode(&bytes, kind == masters::Kind::Skill, csv::MAX_BYTES)?,
            )
            .map(Some);
        }
    }
    Ok(None)
}

pub fn encode(root: &Path, editor: Editor, text: &str) -> Result<String, String> {
    let rows = rows(editor, text.as_bytes())?;
    if editor == Editor::Character {
        let skills = reference_ids(
            root,
            masters::Kind::Skill,
            &[
                "out/data/skill/skill_master.csv",
                "out/data/skill_master.csv",
                "assets/data/skill/skill_master.csv",
                "assets/data/skill_master.csv",
            ],
        )?;
        let tactics = reference_ids(
            root,
            masters::Kind::Tactics,
            &["out/data/tactics/tactics_master.csv"],
        )?;
        return character::encode_rows(
            &serde_json::json!(rows),
            character::References {
                skill_ids: skills.as_ref(),
                tactics_ids: tactics.as_ref(),
                require_skill: true,
                require_tactics: true,
            },
        );
    }
    let kind = kind(editor).ok_or("Invalid Master kind")?;
    let extensions = if kind == masters::Kind::OfflineItem {
        masters::Extensions::default()
    } else {
        let raw = optional_read(
            root,
            "out/config/master_effect_dictionary.json",
            1024 * 1024,
        )?;
        let document = effect_dictionary::load(raw.as_deref())?;
        let rules: Vec<effect_dictionary::Rule> = serde_json::from_value(
            document["rules"][name(editor).ok_or("Invalid Master kind")?].clone(),
        )
        .map_err(|e| e.to_string())?;
        effect_dictionary::extensions(kind, &rules)?
    };
    masters::encode_rows(kind, &rows, &extensions)
}

pub fn files(root: &Path, editor: Editor) -> Result<Vec<String>, String> {
    let name = name(editor).ok_or("Invalid Master kind")?;
    let mut files = Vec::new();
    for folder in tool_catalog::browse_folders(name)? {
        let dir = path::resolve(root, &folder, false).map_err(|e| e.to_string())?;
        if dir.is_dir() {
            for entry in read::list(&dir, &[".csv".into()], 3000, 0).map_err(|e| e.to_string())? {
                if let Some(file) = entry["path"].as_str() {
                    let relative = format!("{folder}/{file}");
                    if editor != Editor::OfflineItem || relative == tool_catalog::OFFLINE_ITEM_PATH
                    {
                        files.push(relative);
                    }
                }
            }
        }
    }
    Ok(files)
}
