use scene_logic::document::{
    FileReference, encode_scene_asset_references, resolve_scene_asset_references,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tools_platform::{path, read};

type Names = BTreeMap<String, Vec<String>>;
struct AssetIndex {
    root: PathBuf,
    directories: BTreeMap<PathBuf, Option<std::time::SystemTime>>,
    names: Arc<Names>,
}
static NAMES: Mutex<Option<AssetIndex>> = Mutex::new(None);

pub fn clear_asset_reference_cache() {
    if let Ok(mut cache) = NAMES.lock() {
        *cache = None;
    }
}

fn modified(directory: &Path) -> Option<std::time::SystemTime> {
    std::fs::symlink_metadata(directory)
        .ok()
        .filter(|metadata| metadata.is_dir() && !path::is_link(metadata))?
        .modified()
        .ok()
}

fn asset_names(root: &Path) -> Result<Arc<Names>, String> {
    let mut cache = NAMES.lock().map_err(|error| error.to_string())?;
    if let Some(index) = cache.as_ref().filter(|index| {
        index.root == root
            && index
                .directories
                .iter()
                .all(|(directory, timestamp)| modified(directory) == *timestamp)
    }) {
        return Ok(index.names.clone());
    }
    let assets = path::resolve(root, "assets", false).map_err(|error| error.to_string())?;
    let mut names = Names::new();
    let mut directories = BTreeMap::new();
    let mut pending = vec![assets.clone()];
    let mut count = 0;
    while let Some(directory) = pending.pop() {
        let timestamp = modified(&directory);
        directories.insert(directory.clone(), timestamp);
        if timestamp.is_none() {
            continue;
        }
        for entry in std::fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let metadata =
                std::fs::symlink_metadata(entry.path()).map_err(|error| error.to_string())?;
            if path::is_link(&metadata) {
                continue;
            }
            let filename = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid asset filename")?;
            if filename.starts_with('.') {
                continue;
            }
            if metadata.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let Some((_, extension)) = filename.rsplit_once('.') else {
                continue;
            };
            if ![
                "png",
                "jpg",
                "jpeg",
                "webp",
                "plist",
                "exportjson",
                "hca",
                "wav",
                "mp3",
                "ogg",
                "usm",
            ]
            .iter()
            .any(|kind| extension.eq_ignore_ascii_case(kind))
            {
                continue;
            }
            count += 1;
            if count > tools_core::resource::MAX_FILES {
                return Err("素材ファイル数の上限を超えています。".into());
            }
            let relative =
                path::relative(&assets, &entry.path()).map_err(|error| error.to_string())?;
            names
                .entry(filename.to_ascii_lowercase())
                .or_default()
                .push(format!("./assets/{relative}"));
        }
    }
    for paths in names.values_mut() {
        paths.sort();
    }
    let names = Arc::new(names);
    *cache = Some(AssetIndex {
        root: root.to_owned(),
        directories,
        names: names.clone(),
    });
    Ok(names)
}

fn candidates(root: &Path, names: &Names, reference: FileReference<'_>) -> Vec<String> {
    names
        .get(&reference.name.to_ascii_lowercase())
        .into_iter()
        .flatten()
        .filter(|file| path::resolve(root, file.trim_start_matches("./"), true).is_ok())
        .cloned()
        .collect()
}

pub fn resolve_wire_scene(root: &Path, mut value: Value) -> Result<Value, String> {
    let mut names = None;
    let mut refreshed = false;
    let mut resolved = BTreeMap::<(String, String), Option<String>>::new();
    let mut digests = BTreeMap::new();
    resolve_scene_asset_references(&mut value, |reference| {
        let key = (reference.name.to_owned(), reference.sha256.to_owned());
        if let Some(path) = resolved.get(&key) {
            return Ok(path.clone());
        }
        if names.is_none() {
            names = Some(asset_names(root)?);
        }
        let mut matches = candidates(root, names.as_ref().expect("asset index"), reference);
        if matches.is_empty() && !refreshed {
            clear_asset_reference_cache();
            names = Some(asset_names(root)?);
            refreshed = true;
            matches = candidates(root, names.as_ref().expect("asset index"), reference);
        }
        let selected = if matches.len() == 1 {
            matches.pop()
        } else {
            matches.into_iter().find(|file| {
                let hash = digests
                    .entry(file.clone())
                    .or_insert_with(|| read::hash_at(root, file.trim_start_matches("./")).ok());
                hash.as_deref() == Some(reference.sha256)
            })
        };
        resolved.insert(key, selected.clone());
        Ok(selected)
    })?;
    Ok(value)
}

pub fn encode_wire_scene(root: &Path, mut value: Value) -> Result<Value, String> {
    let mut hashes = BTreeMap::<String, String>::new();
    encode_scene_asset_references(&mut value, |asset| {
        let path = format!("assets/{}", asset.relative());
        if let Some(hash) = hashes.get(&path) {
            return Ok(hash.clone());
        }
        let hash = read::hash_at(root, &path).map_err(|error| format!("{path}: {error}"))?;
        hashes.insert(path, hash.clone());
        Ok(hash)
    })?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Editor};
    use serde_json::json;
    use std::fs;

    #[test]
    fn scene_load_resolves_original_hash_after_directory_move_and_duplicate_addition() {
        let root =
            std::env::temp_dir().join(format!("tools-scene-reference-{}", std::process::id()));
        fs::create_dir_all(root.join("assets/old")).unwrap();
        fs::create_dir_all(root.join("out/scene")).unwrap();
        fs::write(root.join("assets/old/icon.png"), b"original").unwrap();
        let internal = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"icon":{"file":"./assets/old/icon.png"}},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]});
        let wire = encode_wire_scene(&root, internal.clone()).unwrap();
        let file = "out/scene/sample.json";
        fs::write(root.join(file), wire.to_string()).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(
                &Document::open(&root, Editor::Scene, file).unwrap().text
            )
            .unwrap(),
            internal
        );
        fs::create_dir_all(root.join("assets/new")).unwrap();
        fs::rename(
            root.join("assets/old/icon.png"),
            root.join("assets/new/icon.png"),
        )
        .unwrap();
        fs::write(root.join("assets/old/icon.png"), b"different").unwrap();
        let document = Document::open(&root, Editor::Scene, file).unwrap();
        let resolved: Value = serde_json::from_str(&document.text).unwrap();
        assert_eq!(
            resolved["assets"]["ui"]["image"]["icon"]["file"],
            "./assets/new/icon.png"
        );
        assert_eq!(encode_wire_scene(&root, resolved).unwrap(), wire);
        fs::write(root.join(file), internal.to_string()).unwrap();
        assert!(Document::open(&root, Editor::Scene, file).is_err());
        clear_asset_reference_cache();
        fs::remove_dir_all(root).unwrap();
    }
}
