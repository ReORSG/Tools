use std::{collections::BTreeSet, path::Path};
use tools_core::gacha;
use tools_platform::read;
pub fn master_ids(root: &Path, reference: &(String, String)) -> Result<BTreeSet<u32>, String> {
    if !tools_core::tool_catalog::writable_master_path("character", &reference.0) {
        return Err("Invalid Character Master path".into());
    }
    let raw =
        read::read_at(root, &reference.0, tools_core::csv::MAX_BYTES).map_err(|e| e.to_string())?;
    if read::digest(&raw) != reference.1 {
        return Err("Character Master changed; select it again".into());
    }
    gacha::master_ids(&raw)
}

pub fn gacha_encode(
    root: &Path,
    text: &str,
    reference: Option<&(String, String)>,
) -> Result<String, String> {
    let ids = master_ids(root, reference.ok_or("Select Character Master first")?)?;
    let table = tools_core::json::parse(text.as_bytes(), gacha::MAX_TABLE_BYTES)?;
    let result = gacha::encode_table(&table, &ids)?;
    result["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or("Missing gacha output".into())
}
