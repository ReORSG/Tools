use super::{Outputs, Sources};
use crate::{Result, character, formation, masters, quest, tool_catalog};
use game_logic::master_source as shared;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct MasterReferences {
    pub(super) skills: BTreeSet<u32>,
    pub(super) items: BTreeSet<u32>,
    pub(super) gacha_candidates: BTreeSet<u32>,
}

pub(super) fn collect_masters(
    sources: &mut Sources<'_>,
    outputs: &mut Outputs,
) -> Result<MasterReferences> {
    let mut ids = BTreeMap::<&str, BTreeSet<u32>>::new();
    for (name, kind) in [
        ("skill", masters::Kind::Skill),
        ("ability", masters::Kind::Ability),
        ("tactics", masters::Kind::Tactics),
        ("offline_item", masters::Kind::OfflineItem),
    ] {
        let path = tool_catalog::default_master_path(name)?;
        let rows = masters::parse_csv(kind, sources.read(&path, masters::MAX_BYTES)?)?;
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
        outputs.add(
            path.strip_prefix("out/").ok_or("Invalid Master path")?,
            csv.into_bytes(),
            Some(&format!("{name}_csv")),
        )?;
    }
    if !(1..=4).all(|id| ids["offline_item"].contains(&id)) {
        return Err("Offline Item固定ID 1～4が必要".into());
    }
    let path = tool_catalog::default_master_path("character")?;
    let rows = character::parse_csv(sources.read(&path, 16 * 1024 * 1024)?)?;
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
    let normal: BTreeSet<_> = characters
        .values()
        .map(|row| row.loadout.skill)
        .filter(|id| *id != 0)
        .collect();
    let ultimate: BTreeSet<_> = characters
        .values()
        .map(|row| row.loadout.uf)
        .filter(|id| *id != 0)
        .collect();
    if let Some(id) = normal.intersection(&ultimate).next() {
        return Err(format!(
            "{path}: SkillID {id} が通常Skill列とUF列で重複しています。"
        ));
    }
    for character in characters.values() {
        character.validate_references(&ids["skill"], &ids["tactics"])?;
    }
    ids.insert("character", characters.keys().copied().collect());
    let gacha_candidates = characters
        .values()
        .filter(|record| record.bp != 0)
        .map(|record| record.id)
        .collect();
    outputs.add(
        path.strip_prefix("out/").ok_or("Invalid Master path")?,
        csv.into_bytes(),
        Some("character_csv"),
    )?;
    let path = tool_catalog::FORMATION_PATH;
    let raw = sources.read(path, 32 * 1024 * 1024)?;
    let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    let csv = formation::normalize(text.strip_prefix('\u{feff}').unwrap_or(text), false, false)?;
    shared::formation::parse(&csv)?;
    outputs.add(
        path.strip_prefix("out/").ok_or("Invalid Formation path")?,
        csv.into_bytes(),
        Some("formation_csv"),
    )?;
    for kind in ["character", "skill"] {
        let path = format!("out/data/{kind}/{kind}_quest_display.json");
        if sources.contains(&path) {
            let raw = sources.read(&path, quest::MAX_BYTES)?;
            validate_display(raw, kind, &ids[kind])?;
            outputs.add(
                &path[4..],
                raw.clone(),
                Some(&format!("{kind}_quest_display_json")),
            )?;
        }
    }
    Ok(MasterReferences {
        skills: ids
            .remove("skill")
            .ok_or("Missing published Skill Master IDs")?,
        items: ids
            .remove("offline_item")
            .ok_or("Missing published Offline Item Master IDs")?,
        gacha_candidates,
    })
}

pub fn validate_display(raw: &[u8], kind: &str, ids: &BTreeSet<u32>) -> Result<()> {
    let kind = match kind {
        "character" => shared::display::DisplayKind::Character,
        "skill" => shared::display::DisplayKind::Skill,
        _ => return Err("Invalid display data kind".into()),
    };
    shared::display::read(kind, quest::parse(raw)?, |id| ids.contains(id)).map(|_| ())
}
