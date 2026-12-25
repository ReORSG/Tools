//! Dictionary assembly from metadata supplied by the host. No filesystem traversal,
//! Scene path resolution, publication, or writes.
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub const EXTENSIONS: [&str; 13] = [
    "css",
    "exportjson",
    "hca",
    "html",
    "jpg",
    "js",
    "json",
    "otf",
    "plist",
    "png",
    "ttc",
    "ttf",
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
        *names.entry(name.to_ascii_lowercase()).or_insert(0usize) += 1;
    }
    let files = entries
        .into_iter()
        .map(|(path, digest)| {
            let name = path.rsplit('/').next().ok_or("Invalid asset name")?;
            let sha256 = match digest {
                Some(digest) => digest,
                None if names[&name.to_ascii_lowercase()] == 1 => "0".repeat(64),
                None => return Err("Missing digest for duplicate asset".into()),
            };
            Ok(AssetMetadata { path, sha256 })
        })
        .collect::<Result<Vec<_>>>()?;
    compile_dictionary(&files)
}

/// Metadata and index construction; callers validate Scene-specific asset paths upstream.
pub fn compile_dictionary(files: &[AssetMetadata]) -> Result<Value> {
    if files.len() > MAX_FILES {
        return Err("アセット件数上限超過".into());
    }
    let mut seen = BTreeSet::new();
    let mut groups: BTreeMap<&str, BTreeMap<String, Vec<&AssetMetadata>>> = EXTENSIONS
        .into_iter()
        .map(|e| (e, BTreeMap::new()))
        .collect();
    let mut counts = BTreeMap::<String, usize>::new();
    for entry in files {
        let lower_path = entry.path.to_ascii_lowercase();
        if !valid_digest(&entry.sha256)
            || entry
                .path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
            || entry.path.contains(['\\', ':', '?', '#', '%'])
            || entry.path.chars().any(char::is_control)
            || lower_path.starts_with("assets/")
            || lower_path.starts_with(".versions/")
            || lower_path == "dict/active.json"
            || lower_path.starts_with("dict/generations/")
        {
            return Err("素材メタデータ不正またはパス重複".into());
        }
        let name = entry.path.rsplit('/').next().ok_or("素材名不正")?;
        let (directory, _) = entry.path.rsplit_once('/').unwrap_or(("", name));
        let key = name.to_ascii_lowercase();
        if !seen.insert((directory, key.clone())) {
            return Err("素材の保存先パスが衝突しています。".into());
        }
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
        *counts.entry(key).or_default() += 1;
        group.entry(name.to_owned()).or_default().push(entry);
    }
    let mut outputs = serde_json::Map::new();
    let mut stats = Vec::new();
    let mut total = 0;
    for (ext, group) in groups {
        let n = group.values().map(Vec::len).sum::<usize>();
        let names = group.len();
        let (output, duplicates) = indexed_dictionary(group, &counts);
        let relative = format!("out/dict/{ext}/assets_dict.json");
        total += n;
        stats.push(json!({"extension":format!(".{ext}"),"files":n,"names":names,"duplicates":duplicates,"relative_path":relative}));
        outputs.insert(relative, output);
    }
    Ok(json!({"outputs":outputs,"summary":{"files":total,"extensions":stats}}))
}

fn indexed_dictionary(
    group: BTreeMap<String, Vec<&AssetMetadata>>,
    counts: &BTreeMap<String, usize>,
) -> (Value, usize) {
    if group.is_empty() {
        return (json!({}), 0);
    }
    let parents = group
        .values()
        .flatten()
        .map(|entry| parent(&entry.path))
        .collect::<BTreeSet<_>>();
    let indices = parents
        .iter()
        .enumerate()
        .map(|(index, path)| (*path, index))
        .collect::<BTreeMap<_, _>>();
    let directories = parents
        .iter()
        .map(|path| {
            if path.is_empty() {
                "./assets".into()
            } else {
                format!("./assets/{path}")
            }
        })
        .collect::<Vec<String>>();
    let mut records = BTreeMap::new();
    let mut hash_groups = BTreeMap::new();
    let mut duplicates = BTreeSet::new();
    for (name, entries) in group {
        let key = name.to_ascii_lowercase();
        let mut paths = Vec::with_capacity(entries.len());
        let mut hashes = BTreeMap::<String, Vec<usize>>::new();
        for entry in entries {
            let index = indices[parent(&entry.path)];
            paths.push(index);
            if counts[&key] > 1 {
                hashes.entry(entry.sha256.clone()).or_default().push(index);
            }
        }
        paths.sort_unstable();
        if !hashes.is_empty() {
            duplicates.insert(key);
            for group in hashes.values_mut() {
                group.sort_unstable();
            }
            hash_groups.insert(name.clone(), hashes);
        }
        records.insert(name, paths);
    }
    (
        json!({"directories":directories,"files":records,"hash_groups":hash_groups}),
        duplicates.len(),
    )
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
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
