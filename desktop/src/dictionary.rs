use std::{collections::BTreeMap, fs, path::Path};
use tools_core::resource;
use tools_platform::{path, read, write};

pub struct Preview {
    pub summary: serde_json::Value,
    outputs: BTreeMap<String, Vec<u8>>,
    expected: BTreeMap<String, Option<String>>,
}

fn scan(root: &Path) -> Result<Vec<String>, String> {
    let assets = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
    let mut folders = vec![assets.clone()];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let metadata = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if path::is_link(&metadata) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_str().ok_or("Non-UTF8 asset filename")?;
            if metadata.is_dir() {
                if !scene_logic::migration::generated_path(name) {
                    folders.push(entry.path());
                }
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let Some((_, extension)) = name.rsplit_once('.') else {
                continue;
            };
            if !resource::EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()) {
                continue;
            }
            let relative = path::relative(&assets, &entry.path()).map_err(|e| e.to_string())?;
            // Match the existing dictionary's reserved publication roots.
            let lower = relative.to_ascii_lowercase();
            if lower.starts_with(".versions/")
                || lower.starts_with("assets/")
                || lower == "dict/active.json"
                || lower.starts_with("dict/generations/")
            {
                return Err(format!("Reserved asset path: {relative}"));
            }
            files.push(relative);
            if files.len() > resource::MAX_FILES {
                return Err("Asset count limit exceeded".into());
            }
        }
    }
    files.sort();
    Ok(files)
}

pub(crate) fn metadata(root: &Path) -> Result<Vec<resource::AssetMetadata>, String> {
    let files = scan(root)?;
    let mut counts = BTreeMap::new();
    for file in &files {
        *counts
            .entry(file.rsplit('/').next().unwrap_or_default().to_owned())
            .or_insert(0usize) += 1;
    }
    let mut records = Vec::new();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or_default();
        let digest = if counts[name] > 1 {
            read::hash_at(root, &format!("assets/{file}")).map_err(|e| e.to_string())?
        } else {
            // Unique filenames do not require a content hash in the dictionary contract.
            "0".repeat(64)
        };
        records.push(resource::AssetMetadata {
            path: file,
            sha256: digest,
        });
    }
    Ok(records)
}

pub fn preview(root: &Path) -> Result<Preview, String> {
    let result = resource::compile_dictionary(&metadata(root)?)?;
    let mut outputs = BTreeMap::new();
    let mut expected = BTreeMap::new();
    for (file, value) in result["outputs"]
        .as_object()
        .ok_or("Missing dictionary outputs")?
    {
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        if bytes.len() > write::MAX_WRITE {
            return Err(format!("{file}: output too large"));
        }
        let target = path::resolve(root, file, false).map_err(|e| e.to_string())?;
        let hash = if target.exists() {
            Some(read::hash_at(root, file).map_err(|e| e.to_string())?)
        } else {
            None
        };
        outputs.insert(file.clone(), bytes);
        expected.insert(file.clone(), hash);
    }
    Ok(Preview {
        summary: result["summary"].clone(),
        outputs,
        expected,
    })
}

pub fn generate(root: &Path, previous: &Preview, stamp: &str) -> Result<(), String> {
    let current = preview(root)?;
    if current.outputs != previous.outputs || current.expected != previous.expected {
        return Err("Asset or dictionary contents changed; scan again".into());
    }
    for (file, bytes) in current.outputs {
        let expected = current.expected[&file].as_deref();
        if expected == Some(read::digest(&bytes).as_str()) {
            continue;
        }
        write::atomic_write(
            root,
            &file,
            &bytes,
            write::WritePolicy::Authored {
                expected,
                overwrite: expected.is_some(),
                stamp,
            },
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
