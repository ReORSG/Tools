//! Source-to-public bytes/manifest plan. Scene route parsing/references are provided
//! by SceneLogic; the host must validate and recheck all input hashes before writes.
use crate::{character, formation, gacha, masters, quest, resource, tool_catalog, Result};
use game_logic::master_source as shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
const MANIFEST: &str = "game_assets_manifest.json";
mod manifest;
mod quests;

pub use manifest::{manifest, ManifestEntry};
pub use quests::publish_quest;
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
pub fn validate_display(raw: &[u8], kind: &str, ids: &BTreeSet<u32>) -> Result<()> {
    let kind = match kind {
        "character" => shared::display::DisplayKind::Character,
        "skill" => shared::display::DisplayKind::Skill,
        _ => return Err("Invalid display data kind".into()),
    };
    shared::display::read(kind, quest::parse(raw)?, |id| ids.contains(id)).map(|_| ())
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
        let csv = crate::csv::encode(kind.columns(), &rows, false, false, masters::MAX_BYTES)?;
        let master_ids = match kind {
            masters::Kind::Skill => shared::skill::parse_published_csv(&csv)?
                .into_iter()
                .map(|record| record.id)
                .collect(),
            masters::Kind::Ability => shared::ability::parse(&csv)?.into_keys().collect(),
            masters::Kind::Tactics => shared::tactics::parse(&csv)?.into_keys().collect(),
            masters::Kind::OfflineItem => shared::item::parse(&csv)?
                .into_keys()
                .map(|id| shared::csv::integer(&id))
                .collect::<Result<BTreeSet<_>>>()?,
        };
        ids.insert(name, master_ids);
        add(
            &mut out,
            &mut kinds,
            path.strip_prefix("out/assets/").unwrap_or(&path[4..]),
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
    // Authoring CSV accepts decimal spelling normalization before formal import.
    let rows = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| shared::csv::integer::<u32>(cell.trim()).map(|value| value.to_string()))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let csv = crate::csv::encode(
        &character::COLUMNS,
        &rows,
        false,
        false,
        crate::csv::MAX_BYTES,
    )?;
    let characters = shared::character::parse(&csv)?;
    for character in characters.values() {
        character.validate_references(&ids["skill"], &ids["tactics"])?;
    }
    ids.insert("character", characters.keys().copied().collect());
    let gacha_candidates = characters
        .values()
        .filter(|record| record.bp != 0)
        .map(|record| record.id)
        .collect();
    add(
        &mut out,
        &mut kinds,
        path.strip_prefix("out/assets/").unwrap_or(&path[4..]),
        csv.into_bytes(),
        Some("character_csv"),
    )?;
    let path = tool_catalog::FORMATION_PATH;
    let raw = read(path, 32 * 1024 * 1024)?;
    let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    let csv = formation::normalize(text.strip_prefix('\u{feff}').unwrap_or(text), false, false)?;
    shared::formation::parse(&csv)?;
    add(
        &mut out,
        &mut kinds,
        path.strip_prefix("out/").ok_or("Invalid Formation path")?,
        csv.into_bytes(),
        Some("formation_csv"),
    )?;
    for kind in ["character", "skill"] {
        let path = format!("out/data/{kind}/{kind}_quest_display.json");
        if input.contains_key(&path) {
            let raw = read(&path, quest::MAX_BYTES)?;
            validate_display(raw, kind, &ids[kind])?;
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
        quests::collect_quests(
            input,
            &mut read,
            &mut out,
            &mut kinds,
            &ids["skill"],
            &ids["offline_item"],
            routes_validated,
        )?;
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
