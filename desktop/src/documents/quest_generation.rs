use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use tools_core::{masters, quest_index, quest_random, tool_catalog};
use tools_platform::{invoke, path, read};

type Catalogs = (BTreeSet<u32>, BTreeSet<u32>, BTreeMap<String, String>);
pub fn enemy_catalog(root: &Path) -> Result<Value, String> {
    let folder =
        path::resolve(root, tool_catalog::ENEMY_DIRECTORY, false).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    if folder.is_dir() {
        for entry in fs::read_dir(&folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if !path::is_link(&meta) && meta.is_file() {
                files.push(tool_catalog::FileMetadata {
                    name: entry
                        .file_name()
                        .into_string()
                        .map_err(|_| "Invalid enemy filename")?,
                    size: meta.len(),
                    is_file: true,
                    is_symlink: false,
                });
            }
        }
    }
    tool_catalog::enemy_assets(&files, folder.is_dir())
}

fn catalogs(root: &Path, config: &Value) -> Result<Catalogs, String> {
    let enemies = enemy_catalog(root)?;
    let enemies = enemies["entries"]
        .as_array()
        .ok_or("Missing enemy catalog")?
        .iter()
        .filter_map(|entry| entry["id"].as_u64().and_then(|id| u32::try_from(id).ok()))
        .collect();
    let needs_skills = ["skill1", "skill2"].iter().any(|key| {
        config.get("skill_choices").map_or_else(
            || config["ranges"][*key] != json!([0, 0]),
            |choices| {
                choices[*key]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|id| id != 0))
            },
        )
    });
    let mut skills = None;
    if needs_skills {
        let file = tool_catalog::default_master_path("skill")?;
        if path::resolve(root, &file, false)
            .map_err(|e| e.to_string())?
            .is_file()
        {
            let raw = read::read_at(root, &file, tools_core::csv::MAX_BYTES)
                .map_err(|e| e.to_string())?;
            skills = Some(masters::reference_ids(
                masters::Kind::Skill,
                &tools_core::csv::decode(&raw, true, tools_core::csv::MAX_BYTES)?,
            )?);
        }
        if skills.is_none() {
            return Err("選択したスキルの確認にはスキルマスターが必要です。".into());
        }
    }
    let items = if config["item_master_path"]
        .as_str()
        .is_some_and(|p| !p.is_empty())
        || config["drop_rules"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
        || config["clear_rewards"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    {
        let selected = config["item_master_path"]
            .as_str()
            .filter(|p| !p.is_empty())
            .unwrap_or(tool_catalog::OFFLINE_ITEM_PATH);
        if selected != tool_catalog::OFFLINE_ITEM_PATH {
            return Err("Invalid Offline Item Master path".into());
        }
        let raw = read::read_at(root, selected, masters::MAX_BYTES).map_err(|e| e.to_string())?;
        let result = tool_catalog::item_master(Some(&raw), Some(selected))?;
        serde_json::from_value(result["items"].clone()).map_err(|e| e.to_string())?
    } else {
        BTreeMap::new()
    };
    Ok((enemies, skills.unwrap_or_default(), items))
}

pub fn plan(root: &Path, config: &Value, confirm: Option<(&str, &str)>) -> Result<Value, String> {
    let (index, _) = invoke(
        &json!({"root":root,"operation":"quest_index"}),
        std::io::empty(),
    )
    .map_err(|e| e.to_string())?;
    let entries:Vec<quest_index::FileEntry>=index["items"].as_array().ok_or("Invalid Quest index")?.iter().map(|row|serde_json::from_value(json!({"id":row["id"],"path":row["path"],"size":row["size"],"sha256":row["sha256"]})).map_err(|e|e.to_string())).collect::<Result<_,_>>()?;
    let (enemies, skills, items) = catalogs(root, config)?;
    quest_random::plan(
        config,
        &entries,
        index["revision"].as_str().ok_or("Missing Quest revision")?,
        &enemies,
        &skills,
        &items,
        confirm,
    )
}

pub fn create(root: &Path, config: &Value, preview: &Value) -> Result<Value, String> {
    let revision = preview["revision"]
        .as_str()
        .ok_or("Missing preview revision")?;
    let pool = preview["pool_revision"]
        .as_str()
        .ok_or("Missing pool revision")?;
    let result = plan(root, config, Some((revision, pool)))?;
    let mut files = Vec::new();
    let mut bytes = Vec::new();
    for file in result["paths"].as_array().ok_or("Missing output paths")? {
        let file = file.as_str().ok_or("Invalid output path")?;
        let id = file
            .rsplit('/')
            .next()
            .and_then(quest_index::parse_file_name)
            .ok_or("Invalid generated Quest path")?;
        let text = result["outputs"][file]
            .as_str()
            .ok_or("Missing generated Quest content")?;
        files.push((id, text.len()));
        bytes.extend(text.as_bytes());
    }
    invoke(
        &json!({"root":root,"operation":"quest_create","revision":revision,"files":files}),
        bytes.as_slice(),
    )
    .map(|(value, _)| value)
    .map_err(|e| e.to_string())
}
