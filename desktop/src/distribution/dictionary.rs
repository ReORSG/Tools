use std::{collections::BTreeMap, fs, path::Path};
use tools_core::resource;
use tools_platform::{path, read, write};

pub struct Preview {
    pub summary: serde_json::Value,
    assets: Vec<resource::AssetMetadata>,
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
            #[cfg(windows)]
            let (is_link, kind) = {
                let metadata = entry.metadata().map_err(|e| e.to_string())?;
                (path::is_link(&metadata), metadata.file_type())
            };
            #[cfg(not(windows))]
            let (is_link, kind) = {
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                (kind.is_symlink(), kind)
            };
            if is_link {
                continue;
            }
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or("UTF-8として扱えない素材ファイル名があります。")?;
            if kind.is_dir() {
                if !scene_logic::migration::generated_path(name) {
                    folders.push(entry.path());
                }
                continue;
            }
            if !kind.is_file() {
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
                return Err(format!("予約済みの素材パスです: {relative}"));
            }
            files.push(relative);
            if files.len() > resource::MAX_FILES {
                return Err("素材ファイル数の上限を超えています。".into());
            }
        }
    }
    files.sort();
    Ok(files)
}

pub(crate) fn metadata(root: &Path) -> Result<Vec<resource::AssetMetadata>, String> {
    let files = scan(root)?;
    let mut last_index = std::collections::HashMap::with_capacity(files.len());
    let mut duplicates = vec![false; files.len()];
    for (index, file) in files.iter().enumerate() {
        let name = file
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let Some(previous) = last_index.insert(name, index) {
            duplicates[previous] = true;
            duplicates[index] = true;
        }
    }
    drop(last_index);
    let mut reader = read::HashReader::default();
    let mut records = Vec::with_capacity(files.len());
    for (file, duplicate) in files.into_iter().zip(duplicates) {
        let digest = if duplicate {
            reader
                .hash_at(root, &format!("assets/{file}"))
                .map_err(|e| e.to_string())?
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

pub fn initialize(root: &Path) -> Result<(), String> {
    let mut missing = Vec::new();
    for extension in resource::EXTENSIONS {
        let file = format!("out/dict/{extension}/assets_dict.json");
        let target = path::resolve(root, &file, false).map_err(|e| e.to_string())?;
        match fs::metadata(target) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return Err(format!("{file}: ファイルではありません。")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing.push(file),
            Err(error) => return Err(format!("{file}: {error}")),
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let assets = metadata(root)?;
    // Leave an empty workspace eligible for initialization after assets are added.
    if assets.is_empty() {
        return Ok(());
    }
    let result = resource::compile_dictionary(&assets)?;
    for file in missing {
        let value = result["outputs"]
            .get(&file)
            .ok_or_else(|| format!("{file}: 辞書の出力データがありません。"))?;
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        write::atomic_write(
            root,
            &file,
            &bytes,
            write::WritePolicy::Authored {
                expected: None,
                overwrite: false,
            },
        )
        .map_err(|error| format!("{file}: {error}"))?;
    }
    Ok(())
}

pub fn preview(root: &Path) -> Result<Preview, String> {
    let assets = metadata(root)?;
    let result = resource::compile_dictionary(&assets)?;
    let mut summary = result["summary"].clone();
    let mut outputs = BTreeMap::new();
    let mut expected = BTreeMap::new();
    for (file, value) in result["outputs"]
        .as_object()
        .ok_or("辞書の出力データを取得できません。")?
    {
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        if bytes.len() > write::MAX_WRITE {
            return Err(format!("{file}: 辞書の出力サイズが上限を超えています。"));
        }
        outputs.insert(file.clone(), bytes);
        expected.insert(file.clone(), dictionary_hash(root, file)?);
    }
    for row in summary["extensions"]
        .as_array_mut()
        .ok_or("辞書の集計情報がありません。")?
    {
        let path = row["relative_path"]
            .as_str()
            .ok_or("辞書の出力先がありません。")?;
        let bytes = outputs.get(path).ok_or("辞書の出力データがありません。")?;
        let state = match expected.get(path).and_then(Option::as_ref) {
            None => "新規",
            Some(hash) if hash == &read::digest(bytes) => "変更なし",
            Some(_) => "更新",
        };
        row["state"] = state.into();
        row["bytes"] = bytes.len().into();
    }
    Ok(Preview {
        summary,
        assets,
        outputs,
        expected,
    })
}

fn dictionary_hash(root: &Path, file: &str) -> Result<Option<String>, String> {
    let target = path::resolve(root, file, false).map_err(|e| e.to_string())?;
    if target.exists() {
        read::hash_at(root, file)
            .map(Some)
            .map_err(|error| format!("{file}: {error}"))
    } else {
        Ok(None)
    }
}

pub fn generate(root: &Path, previous: &Preview, _stamp: &str) -> Result<(), String> {
    let changed = "素材または辞書が変更されています。もう一度走査してください。";
    // The sorted paths and duplicate hashes fully determine the serialized dictionaries.
    if metadata(root)? != previous.assets {
        return Err(changed.into());
    }
    for (file, expected) in &previous.expected {
        if dictionary_hash(root, file)? != *expected {
            return Err(changed.into());
        }
    }
    for (file, bytes) in &previous.outputs {
        let expected = previous.expected[file].as_deref();
        if expected.is_some_and(|hash| hash == read::digest(bytes)) {
            continue;
        }
        write::atomic_write(
            root,
            file,
            bytes,
            write::WritePolicy::Authored {
                expected,
                overwrite: expected.is_some(),
            },
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_preserves_spelling_and_hashes_duplicate_candidates() {
        let root =
            std::env::temp_dir().join(format!("tools-dictionary-index-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(root.join("assets/a")).unwrap();
        fs::create_dir_all(root.join("assets/b")).unwrap();
        fs::write(root.join("assets/a/same.png"), b"first").unwrap();
        fs::write(root.join("assets/b/SAME.PNG"), b"second").unwrap();
        assert!(preview(&root).is_err());
        fs::remove_file(root.join("assets/b/SAME.PNG")).unwrap();
        fs::write(root.join("assets/b/same.png"), b"second").unwrap();
        fs::write(root.join("assets/a/Example.TTF"), b"synthetic font").unwrap();
        fs::write(root.join("assets/b/Example.otf"), b"synthetic font").unwrap();
        let before = preview(&root).unwrap();
        fs::write(root.join("assets/a/same.png"), b"changed").unwrap();
        assert!(generate(&root, &before, "20261223_000000").is_err());
        assert!(!root.join("out").exists());
        fs::write(root.join("assets/a/same.png"), b"first").unwrap();
        generate(&root, &before, "20261223_000000").unwrap();
        let png: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("out/dict/png/assets_dict.json")).unwrap())
                .unwrap();
        assert_eq!(
            png["directories"],
            serde_json::json!(["./assets/a", "./assets/b"])
        );
        assert_eq!(png["files"], serde_json::json!({"same.png":[0,1]}));
        assert_eq!(
            png["hash_groups"]["same.png"][resource::sha256(b"first")],
            serde_json::json!([0])
        );
        assert_eq!(
            png["hash_groups"]["same.png"][resource::sha256(b"second")],
            serde_json::json!([1])
        );
        assert_eq!(preview(&root).unwrap().outputs, before.outputs);
        let png_path = root.join("out/dict/png/assets_dict.json");
        let json_path = root.join("out/dict/json/assets_dict.json");
        let saved = preview(&root).unwrap();
        fs::write(&json_path, b"{}\n").unwrap();
        assert!(generate(&root, &saved, "20261223_000000").is_err());
        fs::remove_file(&png_path).unwrap();
        initialize(&root).unwrap();
        assert_eq!(
            fs::read(&png_path).unwrap(),
            before.outputs["out/dict/png/assets_dict.json"]
        );
        assert_eq!(fs::read(&json_path).unwrap(), b"{}\n");
        let ttf: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("out/dict/ttf/assets_dict.json")).unwrap())
                .unwrap();
        assert_eq!(ttf["files"], serde_json::json!({"Example.TTF":[0]}));
        let otf: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("out/dict/otf/assets_dict.json")).unwrap())
                .unwrap();
        assert_eq!(otf["files"], serde_json::json!({"Example.otf":[0]}));
        assert_eq!(
            fs::read(root.join("out/dict/ttc/assets_dict.json")).unwrap(),
            br#"{"directories":[],"files":{},"hash_groups":{}}"#
        );
        fs::remove_dir_all(root).unwrap();
    }
}
