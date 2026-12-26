//! Source-to-public bytes/manifest plan. Scene route parsing/references are provided
//! by SceneLogic; the host must validate and recheck all input hashes before writes.
use crate::{gacha, resource, tool_catalog, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
const MANIFEST: &str = "game_assets_manifest.json";
mod manifest;
mod masters;
mod outputs;
mod quests;

pub use manifest::{manifest, ManifestEntry};
pub use masters::validate_display;
use outputs::Outputs;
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
    let mut sources = BTreeMap::new();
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
    let references = masters::collect_masters(input, &mut read, &mut outputs)?;
    if opts.include_gacha {
        for kind in ["rare", "normal"] {
            let path = tool_catalog::gacha_path(kind, 0)?;
            let raw = read(&path, gacha::MAX_TABLE_BYTES)?;
            gacha::validate_table(
                &crate::json::parse(raw, gacha::MAX_TABLE_BYTES)?,
                &references.gacha_candidates,
            )?;
            outputs.add(&path[7..], raw.clone(), Some("gacha_json"))?;
        }
    }
    if opts.include_quests {
        quests::collect_quests(
            input,
            &mut read,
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
        sources,
    })
}
pub fn check_revisions(plan: &Plan, current: &BTreeMap<String, String>) -> Result<()> {
    if plan.sources.iter().any(|(p, h)| current.get(p) != Some(h)) {
        return Err("公開準備後に原本が変更されました".into());
    }
    Ok(())
}
