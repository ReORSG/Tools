use crate::{resource, tool_catalog, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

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
