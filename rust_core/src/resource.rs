//! Dictionary assembly from metadata supplied by the host. No filesystem traversal,
//! Scene path resolution, publication, or writes.
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub const EXTENSIONS: [&str; 10] = [
    "css",
    "exportjson",
    "hca",
    "html",
    "jpg",
    "js",
    "json",
    "plist",
    "png",
    "usm",
];
pub const MAX_FILES: usize = 250_000;
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AssetMetadata {
    pub path: String,
    pub sha256: String,
}
/// Singleton filenames need no content digest. Duplicate filenames always do.
pub fn compile_compact_dictionary(entries: Vec<(String, Option<String>)>) -> Result<Value> {
    let mut names = BTreeMap::new();
    for (path, _) in &entries {
        let name = path.rsplit('/').next().ok_or("Invalid asset name")?;
        *names.entry(name.to_owned()).or_insert(0usize) += 1;
    }
    let files = entries
        .into_iter()
        .map(|(path, digest)| {
            let name = path.rsplit('/').next().ok_or("Invalid asset name")?;
            let sha256 = match digest {
                Some(digest) => digest,
                None if names[name] == 1 => "0".repeat(64),
                None => return Err("Missing digest for duplicate asset".into()),
            };
            Ok(AssetMetadata { path, sha256 })
        })
        .collect::<Result<Vec<_>>>()?;
    compile_dictionary(&files)
}

/// This is only metadata sanity checking; canonical Scene asset path policy
/// belongs to SceneLogic and the caller must apply it upstream.
pub fn compile_dictionary(files: &[AssetMetadata]) -> Result<Value> {
    if files.len() > MAX_FILES {
        return Err("アセット件数上限超過".into());
    }
    let mut seen = BTreeSet::new();
    let mut groups: BTreeMap<&str, BTreeMap<String, Vec<&AssetMetadata>>> = EXTENSIONS
        .into_iter()
        .map(|e| (e, BTreeMap::new()))
        .collect();
    let mut case = BTreeMap::<String, String>::new();
    for entry in files {
        if !valid_digest(&entry.sha256)
            || entry
                .path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
            || entry.path.contains(['\\', ':'])
            || entry.path.chars().any(char::is_control)
            || !seen.insert(&entry.path)
        {
            return Err("素材メタデータ不正またはパス重複".into());
        }
        let name = entry.path.rsplit('/').next().ok_or("素材名不正")?;
        let Some((stem, suffix)) = name.rsplit_once('.') else {
            continue;
        };
        let ext = suffix.to_ascii_lowercase();
        let Some(group) = groups.get_mut(ext.as_str()) else {
            continue;
        };
        if stem.is_empty()
            || !stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_(). -".contains(&b))
        {
            return Err(format!("素材名不正: {name}"));
        }
        let key = name.to_ascii_lowercase();
        if let Some(previous) = case.insert(key, name.to_owned()) {
            if previous != name {
                return Err("素材名の大小文字衝突".into());
            }
        }
        group.entry(name.to_owned()).or_default().push(entry);
    }
    let mut outputs = serde_json::Map::new();
    let mut stats = Vec::new();
    let mut total = 0;
    for (ext, group) in groups {
        let mut records = serde_json::Map::new();
        let mut duplicates = 0;
        let mut n = 0;
        for (name, entries) in group {
            n += entries.len();
            let value = if entries.len() == 1 {
                json!({"path":entries[0].path,"paths":{}})
            } else {
                duplicates += 1;
                let mut hashes = serde_json::Map::new();
                for e in entries {
                    let bucket = hashes.entry(e.sha256.clone()).or_insert(json!([]));
                    bucket
                        .as_array_mut()
                        .ok_or("hash bucket不正")?
                        .push(json!(e.path));
                }
                json!({"path":"","paths":hashes})
            };
            records.insert(name, value);
        }
        let relative = format!("out/dict/{ext}/assets_dict.json");
        total += n;
        stats.push(json!({"extension":format!(".{ext}"),"files":n,"names":records.len(),"duplicates":duplicates,"relative_path":relative}));
        outputs.insert(relative, Value::Object(records));
    }
    Ok(json!({"outputs":outputs,"summary":{"files":total,"extensions":stats}}))
}
/// Compare generated dictionary bytes with the host's current snapshots.
pub fn preview(
    files: &[AssetMetadata],
    current: &BTreeMap<String, Option<Vec<u8>>>,
) -> Result<Value> {
    let d = compile_dictionary(files)?;
    let mut expected = serde_json::Map::new();
    let mut changes = vec![];
    let mut bytes = serde_json::Map::new();
    for ext in EXTENSIONS {
        let path = format!("out/dict/{ext}/assets_dict.json");
        let content = serde_json::to_vec(&d["outputs"][&path]).map_err(|e| e.to_string())?;
        if content.len() > 32 * 1024 * 1024 {
            return Err("素材辞書容量上限超過".into());
        }
        let old = current.get(&path).and_then(Option::as_ref);
        expected.insert(path.clone(), json!(old.map(|b| sha256(b))));
        if old != Some(&content) {
            changes.push(path.clone());
        }
        bytes.insert(path, json!(content));
    }
    let mut out = d["summary"].clone();
    out["expected_sha256"] = Value::Object(expected);
    out["changes"] = json!(changes);
    out["outputs"] = Value::Object(bytes);
    Ok(out)
}
pub fn confirm(
    files: &[AssetMetadata],
    current: &BTreeMap<String, Option<Vec<u8>>>,
    expected: &Value,
) -> Result<Value> {
    let p = preview(files, current)?;
    if &p["expected_sha256"] != expected {
        return Err("素材辞書が更新されました".into());
    }
    Ok(p)
}
