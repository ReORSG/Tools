//! Source-to-public bytes/manifest plan. Scene route parsing/references are provided
//! by SceneLogic; the host must validate and recheck all input hashes before writes.
use crate::{character, formation, gacha, masters, quest, resource, tool_catalog, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
const MANIFEST: &str = "game_assets_manifest.json";
const ROUTES: &str = "out/data/quest/quest_routes.json";
#[derive(Default, Deserialize)]
pub struct Options {
    #[serde(default)]
    pub include_quests: bool,
    #[serde(default)]
    pub include_gacha: bool,
    #[serde(default)]
    pub include_dictionaries: bool,
}
#[derive(Serialize)]
pub struct Plan {
    pub outputs: BTreeMap<String, Vec<u8>>,
    pub sources: BTreeMap<String, String>,
}
fn add(
    out: &mut BTreeMap<String, Vec<u8>>,
    kinds: &mut BTreeMap<String, String>,
    path: &str,
    data: Vec<u8>,
    kind: Option<&str>,
) -> Result<()> {
    if !tool_catalog::relative_path(path) || out.insert(path.into(), data).is_some() {
        return Err("公開出力先不正または重複".into());
    }
    if let Some(kind) = kind {
        kinds.insert(path.into(), kind.into());
    }
    Ok(())
}
fn compact(v: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(v).map_err(|e| e.to_string())
}
fn display(doc: &Value, group: &str, fields: &[&str], ids: &BTreeSet<u32>) -> Result<()> {
    if doc.as_object().is_none_or(|o| o.len() != 2) || doc["schema_version"].as_u64() != Some(1) {
        return Err("表示用JSON形式不正".into());
    }
    for (id, row) in doc[group].as_object().ok_or("表示用JSON辞書不正")? {
        let id = crate::canonical(id, 0, u32::MAX as u64)? as u32;
        if !ids.contains(&id) || row.as_object().is_none_or(|o| o.len() != fields.len()) {
            return Err("表示用JSONのIDまたは項目不正".into());
        }
        for f in fields {
            let low = if *f == "animationeffect" {
                i32::MIN as i64
            } else {
                0
            };
            if !row[*f]
                .as_i64()
                .is_some_and(|n| (low..=i32::MAX as i64).contains(&n))
            {
                return Err("表示用JSON整数不正".into());
            }
        }
    }
    Ok(())
}
pub fn validate_display(raw: &[u8], kind: &str, ids: &BTreeSet<u32>) -> Result<()> {
    let (group, fields) = match kind {
        "character" => ("characters", &["animationeffect"][..]),
        "skill" => ("skills", &["voice", "skillcost"][..]),
        _ => return Err("Invalid display data kind".into()),
    };
    display(&quest::parse(raw)?, group, fields, ids)
}

pub fn publish_quest(
    raw: &[u8],
    quest_id: u32,
    skills: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
) -> Result<Option<String>> {
    let mut doc = quest::parse(raw).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    let mut changed = false;
    if let Some(statuses) = doc["enemy_status"].as_object_mut() {
        for (id, status) in statuses {
            if !status.is_object() {
                continue;
            }
            let mut resolved = [0; 2];
            for (index, field) in ["skill1", "skill2"].into_iter().enumerate() {
                let label = format!("Quest {quest_id}/EnemyID {id}/{field}: {}", status[field]);
                let value = quest::public_skill_id(&status[field])
                    .map_err(|error| format!("{label}: {error}"))?;
                if value != 0 && !skills.contains(&value) {
                    return Err(format!("{label}: Skill Master ID missing"));
                }
                resolved[index] = value;
            }
            if resolved[0] != 0 && resolved[0] == resolved[1] {
                return Err(format!(
                    "Quest {quest_id}/EnemyID {id}/skill2: \u{91cd}\u{8907} Skill ID {}",
                    resolved[1]
                ));
            }
            for (field, value) in ["skill1", "skill2"].into_iter().zip(resolved) {
                changed |= status[field].is_string();
                status[field] = json!(value);
            }
        }
    }
    let serialized = quest::serialize(&doc).map_err(|error| format!("QUEST_STRUCTURE: {error}"))?;
    let findings = quest::references(&doc, None, Some(skills), Some(items));
    if let Some(finding) = findings.iter().find(|f| f.severity == "reference_error") {
        return Err(format!(
            "Quest {quest_id}{}: Offline Item ID: {}",
            finding.path, finding.message
        ));
    }
    Ok(changed.then_some(serialized))
}

#[derive(Deserialize, Serialize)]
pub struct ManifestEntry {
    pub path: String,
    pub kind: String,
    pub size_bytes: usize,
    pub sha256: String,
}
pub fn manifest(mut files: Vec<ManifestEntry>) -> Result<Value> {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut paths = BTreeSet::new();
    for file in &files {
        if !tool_catalog::relative_path(&file.path)
            || !resource::valid_digest(&file.sha256)
            || !paths.insert(&file.path)
        {
            return Err("Invalid or duplicate manifest entry".into());
        }
    }
    for file in &mut files {
        file.path = format!("./assets/{}", file.path);
    }
    Ok(json!({"schema_version":1,"files":files}))
}

pub fn collect(
    input: &BTreeMap<String, Vec<u8>>,
    opts: &Options,
    assets: &[resource::AssetMetadata],
    routes_validated: bool,
) -> Result<Plan> {
    let mut out = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    let mut read = |path: &str, limit: usize| -> Result<&Vec<u8>> {
        let b = input
            .get(path)
            .ok_or_else(|| format!("原本がありません: {path}"))?;
        if b.len() > limit {
            return Err(format!("原本サイズ上限超過: {path}"));
        }
        sources.insert(path.into(), resource::sha256(b));
        Ok(b)
    };
    let mut ids = BTreeMap::<&str, BTreeSet<u32>>::new();
    for (name, kind) in [
        ("skill", masters::Kind::Skill),
        ("ability", masters::Kind::Ability),
        ("tactics", masters::Kind::Tactics),
        ("offline_item", masters::Kind::OfflineItem),
    ] {
        let path = tool_catalog::default_master_path(name)?;
        let rows = masters::parse_csv(kind, read(&path, masters::MAX_BYTES)?)?;
        if rows.is_empty() {
            return Err(format!("{path}: 空のMaster"));
        }
        let csv = masters::encode_rows(kind, &rows, &Default::default())?;
        ids.insert(
            name,
            rows.iter()
                .map(|r| r[0].parse::<u32>().map_err(|_| "Master ID不正".into()))
                .collect::<Result<_>>()?,
        );
        add(
            &mut out,
            &mut kinds,
            &path[4..],
            csv.into_bytes(),
            Some(&format!("{name}_csv")),
        )?;
    }
    if !(1..=4).all(|id| ids["offline_item"].contains(&id)) {
        return Err("Offline Item固定ID 1～4が必要".into());
    }
    let path = tool_catalog::default_master_path("character")?;
    let rows = character::parse_csv(read(&path, 16 * 1024 * 1024)?)?;
    if rows.is_empty() {
        return Err("Character Masterが空です".into());
    }
    let rows = json!(rows);
    let values = character::validate_rows(
        &rows,
        character::References {
            skill_ids: Some(&ids["skill"]),
            tactics_ids: Some(&ids["tactics"]),
            require_skill: true,
            require_tactics: true,
        },
    )?;
    let csv = character::encode_rows(
        &json!(values),
        character::References {
            skill_ids: Some(&ids["skill"]),
            tactics_ids: Some(&ids["tactics"]),
            require_skill: true,
            require_tactics: true,
        },
    )?;
    ids.insert("character", values.iter().map(|r| r[0]).collect());
    let gacha_candidates = values
        .iter()
        .filter(|row| row[2] != 0)
        .map(|row| row[0])
        .collect();
    add(
        &mut out,
        &mut kinds,
        &path[4..],
        csv.into_bytes(),
        Some("character_csv"),
    )?;
    let path = "out/data/formation/formation.csv";
    let raw = read(path, 32 * 1024 * 1024)?;
    let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    let csv = formation::normalize(text.strip_prefix('\u{feff}').unwrap_or(text), false, false)?;
    add(
        &mut out,
        &mut kinds,
        &path[4..],
        csv.into_bytes(),
        Some("formation_csv"),
    )?;
    for (kind, group, fields) in [
        ("character", "characters", &["animationeffect"][..]),
        ("skill", "skills", &["voice", "skillcost"][..]),
    ] {
        let path = format!("out/data/{kind}/{kind}_quest_display.json");
        if input.contains_key(&path) {
            let raw = read(&path, quest::MAX_BYTES)?;
            display(&quest::parse(raw)?, group, fields, &ids[kind])?;
            add(
                &mut out,
                &mut kinds,
                &path[4..],
                raw.clone(),
                Some(&format!("{kind}_quest_display_json")),
            )?;
        }
    }
    if opts.include_gacha {
        for kind in ["rare", "normal"] {
            let path = tool_catalog::gacha_path(kind, 0)?;
            let raw = read(&path, gacha::MAX_TABLE_BYTES)?;
            gacha::validate_table(
                &crate::json::parse(raw, gacha::MAX_TABLE_BYTES)?,
                &gacha_candidates,
            )?;
            add(
                &mut out,
                &mut kinds,
                &path[7..],
                raw.clone(),
                Some("gacha_json"),
            )?;
        }
    }
    if opts.include_quests {
        let paths: Vec<_> = input
            .keys()
            .filter(|p| {
                p.strip_prefix("out/quest/")
                    .is_some_and(|n| !n.contains('/') && n.ends_with(".json"))
            })
            .collect();
        if paths.is_empty() {
            return Err("Quest JSONなし".into());
        }
        for path in paths {
            let id =
                crate::quest_index::parse_file_name(&path[10..]).ok_or("Invalid Quest filename")?;
            let raw = read(path, quest::MAX_BYTES)?;
            let serialized = publish_quest(raw, id, &ids["skill"], &ids["offline_item"])?;
            add(
                &mut out,
                &mut kinds,
                &path[4..],
                serialized
                    .map(String::into_bytes)
                    .unwrap_or_else(|| raw.clone()),
                Some("quest_json"),
            )?;
        }
        // Route bytes are permitted only after the SceneLogic adapter supplies a validated result.
        if input.contains_key(ROUTES) {
            let raw = read(ROUTES, quest::MAX_BYTES)?;
            let routes = crate::quest_routes::parse(raw)?;
            let quest_ids = kinds
                .iter()
                .filter(|(_, k)| k.as_str() == "quest_json")
                .filter_map(|(p, _)| {
                    p.rsplit('/')
                        .next()
                        .and_then(crate::quest_index::parse_file_name)
                })
                .collect();
            crate::quest_routes::check_quest_ids(&routes, &quest_ids)?;
            if routes.as_object().is_some_and(|m| !m.is_empty()) {
                if !routes_validated {
                    return Err("SceneLogicでQuest遷移の検証が必要".into());
                }
                let mut candidates = input.keys().filter(|path| {
                    path.starts_with("out/scene/")
                        && path.rsplit('/').next() == Some("quest_select.json")
                });
                let path = candidates.next().ok_or("Quest Select Scene missing")?;
                if candidates.next().is_some() {
                    return Err("Duplicate Quest Select Scene".into());
                }
                read(path, 32 * 1024 * 1024)?;
            }
            add(
                &mut out,
                &mut kinds,
                &ROUTES[4..],
                raw.clone(),
                Some("quest_routes_json"),
            )?;
        }
    }
    if opts.include_dictionaries {
        let generated = resource::compile_dictionary(assets)?;
        let mut entries = vec![];
        for ext in resource::EXTENSIONS {
            let relative = format!("{ext}/assets_dict.json");
            let path = format!("out/dict/{relative}");
            let data = compact(generated["outputs"].get(&path).ok_or("辞書出力欠落")?)?;
            entries.push(json!({"path":relative,"sha256":resource::sha256(&data)}));
            add(
                &mut out,
                &mut kinds,
                &format!("dict/{relative}"),
                data,
                Some("asset_dictionary"),
            )?;
        }
        add(
            &mut out,
            &mut kinds,
            "asset_dictionary_sha256.json",
            compact(&json!({"files":entries}))?,
            None,
        )?;
    }
    let files = kinds
        .iter()
        .map(|(path, kind)| ManifestEntry {
            path: path.clone(),
            kind: kind.clone(),
            size_bytes: out[path].len(),
            sha256: resource::sha256(&out[path]),
        })
        .collect();
    add(
        &mut out,
        &mut kinds,
        MANIFEST,
        compact(&manifest(files)?)?,
        None,
    )?;
    Ok(Plan {
        outputs: out,
        sources,
    })
}
pub fn check_revisions(plan: &Plan, current: &BTreeMap<String, String>) -> Result<()> {
    if plan.sources.iter().any(|(p, h)| current.get(p) != Some(h)) {
        return Err("公開準備後に原本が変更されました".into());
    }
    Ok(())
}
