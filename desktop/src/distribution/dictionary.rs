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
            let metadata = entry.metadata().map_err(|e| e.to_string())?;
            if path::is_link(&metadata) {
                continue;
            }
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or("UTF-8として扱えない素材ファイル名があります。")?;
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
    let mut counts = BTreeMap::new();
    for file in &files {
        *counts
            .entry(
                file.rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase(),
            )
            .or_insert(0usize) += 1;
    }
    let mut records = Vec::new();
    for file in files {
        let name = file
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let digest = if counts[&name] > 1 {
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
    let result = resource::compile_dictionary(&metadata(root)?)?;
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

pub fn generate(root: &Path, previous: &Preview, _stamp: &str) -> Result<(), String> {
    let current = preview(root)?;
    if current.outputs != previous.outputs || current.expected != previous.expected {
        return Err("素材または辞書が変更されています。もう一度走査してください。".into());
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
    fn generate_preserves_spelling_and_hashes_case_insensitive_candidates() {
        let root =
            std::env::temp_dir().join(format!("tools-dictionary-index-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(root.join("assets/a")).unwrap();
        fs::create_dir_all(root.join("assets/b")).unwrap();
        fs::write(root.join("assets/a/same.png"), b"first").unwrap();
        fs::write(root.join("assets/b/SAME.PNG"), b"second").unwrap();
        fs::write(root.join("assets/a/Example.TTF"), b"synthetic font").unwrap();
        fs::write(root.join("assets/b/Example.otf"), b"synthetic font").unwrap();
        let before = preview(&root).unwrap();
        generate(&root, &before, "20261223_000000").unwrap();
        let png: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("out/dict/png/assets_dict.json")).unwrap())
                .unwrap();
        assert_eq!(
            png["directories"],
            serde_json::json!(["./assets/a", "./assets/b"])
        );
        assert_eq!(
            png["files"],
            serde_json::json!({"same.png":[0],"SAME.PNG":[1]})
        );
        assert_eq!(
            png["hash_groups"]["same.png"][resource::sha256(b"first")],
            serde_json::json!([0])
        );
        assert_eq!(
            png["hash_groups"]["SAME.PNG"][resource::sha256(b"second")],
            serde_json::json!([1])
        );
        assert_eq!(preview(&root).unwrap().outputs, before.outputs);
        let png_path = root.join("out/dict/png/assets_dict.json");
        let json_path = root.join("out/dict/json/assets_dict.json");
        fs::write(&json_path, b"{}\n").unwrap();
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
