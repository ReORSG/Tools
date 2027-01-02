//! Source-to-public bytes/manifest plan. Scene route parsing/references are provided
//! by SceneLogic; the host must validate and recheck all input hashes before writes.
use crate::{Result, gacha, resource, tool_catalog};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
const MANIFEST: &str = "game_assets_manifest.json";
mod manifest;
mod masters;
mod outputs;
mod quests;
mod sources;

pub use manifest::{ManifestEntry, manifest};
pub use masters::validate_display;
use outputs::Outputs;
pub use quests::publish_quest;
use sources::Sources;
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
fn compact(v: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(v).map_err(|e| e.to_string())
}
pub fn collect(
    input: &BTreeMap<String, Vec<u8>>,
    opts: &Options,
    assets: &[resource::AssetMetadata],
    routes_validated: bool,
) -> Result<Plan> {
    let mut outputs = Outputs::default();
    let mut sources = Sources::new(input);
    let references = masters::collect_masters(&mut sources, &mut outputs)?;
    if opts.include_gacha {
        let dictionary = crate::quest::parse(
            sources.read(gacha::COLLECTION_DICTIONARY, crate::quest::MAX_BYTES)?,
        )?;
        for kind in ["rare", "normal"] {
            let path = tool_catalog::gacha_path(kind, 0)?;
            let raw = sources.read(&path, gacha::MAX_TABLE_BYTES)?;
            let table = crate::json::parse(raw, gacha::MAX_TABLE_BYTES)?;
            gacha::validate_schedule(&table, 0)?;
            gacha::validate_table(&table, &references.gacha_candidates)?;
            for (rarity, id) in gacha::ranked_candidates(&table) {
                let file = gacha::collection_rank_path(id, &dictionary)?;
                let collection =
                    crate::quest::parse(sources.read(&file, crate::quest::MAX_BYTES)?)?;
                gacha::validate_rank(id, rarity, &collection)
                    .map_err(|error| format!("{path}: {error}"))?;
            }
            outputs.add(&path[7..], raw.clone(), Some("gacha_json"))?;
        }
    }
    if opts.include_quests {
        quests::collect_quests(
            &mut sources,
            &mut outputs,
            &references.skills,
            &references.items,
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
            outputs.add(&format!("dict/{relative}"), data, Some("asset_dictionary"))?;
        }
        outputs.add(
            "asset_dictionary_sha256.json",
            compact(&json!({"files":entries}))?,
            None,
        )?;
    }
    let manifest_bytes = compact(&manifest(outputs.manifest_entries())?)?;
    outputs.add(MANIFEST, manifest_bytes, None)?;
    Ok(Plan {
        outputs: outputs.into_files(),
        sources: sources.into_revisions(),
    })
}
pub fn check_revisions(plan: &Plan, current: &BTreeMap<String, String>) -> Result<()> {
    if plan.sources.iter().any(|(p, h)| current.get(p) != Some(h)) {
        return Err("公開準備後に原本が変更されました".into());
    }
    Ok(())
}
