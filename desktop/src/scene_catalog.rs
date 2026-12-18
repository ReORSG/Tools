use scene_logic::transition::SceneName;
use std::{collections::BTreeMap, path::Path};
use tools_platform::path;

pub fn name(file: &str) -> Option<&str> {
    let relative = file.strip_prefix("out/scene/")?;
    let (directory, file) = relative.rsplit_once('/').unwrap_or(("", relative));
    if relative.contains('/')
        && directory.split('/').any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
    {
        return None;
    }
    let name = file.strip_suffix(".json")?;
    SceneName::new(name).map(SceneName::as_str)
}

pub fn destination(folder: &str, scene: &str) -> Result<String, String> {
    let file = if folder.is_empty() {
        format!("out/scene/{scene}.json")
    } else {
        format!("out/scene/{folder}/{scene}.json")
    };
    if name(&file) != Some(scene) {
        return Err("無効なシーン名またはフォルダーです。".into());
    }
    Ok(file)
}

pub fn folder(file: &str) -> &str {
    file.strip_prefix("out/scene/")
        .and_then(|relative| relative.rsplit_once('/'))
        .map_or("", |(folder, _)| folder)
}

pub fn files(root: &Path) -> Result<Vec<String>, String> {
    let directory = path::resolve(root, "out/scene", false).map_err(|e| e.to_string())?;
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut pending = vec![directory.clone()];
    let mut files = Vec::new();
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let metadata = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if path::is_link(&metadata) {
                return Err("Sceneフォルダーのリンクは許可されません。".into());
            }
            if metadata.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if !metadata.is_file() || entry.path().extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let relative = path::relative(&directory, &entry.path()).map_err(|e| e.to_string())?;
            if relative == "scene_index.json" {
                continue;
            }
            let file = format!("out/scene/{relative}");
            if name(&file).is_none() {
                return Err(format!("無効なSceneパス: {file}"));
            }
            files.push(file);
        }
    }
    files.sort();
    Ok(files)
}

pub fn catalogue(root: &Path, exclude: Option<&str>) -> Result<BTreeMap<String, String>, String> {
    let mut scenes = BTreeMap::new();
    for file in files(root)? {
        if exclude == Some(file.as_str()) {
            continue;
        }
        let scene = name(&file).expect("validated scene path").to_owned();
        if let Some(previous) = scenes.insert(scene.clone(), file.clone()) {
            return Err(format!(
                "Scene名が重複しています: {scene} ({previous}, {file})"
            ));
        }
    }
    Ok(scenes)
}

pub fn resolve(root: &Path, scene: &str) -> Result<String, String> {
    if SceneName::new(scene).is_none() {
        return Err("無効なScene名です。".into());
    }
    catalogue(root, None)?
        .remove(scene)
        .ok_or_else(|| format!("Sceneが見つかりません: {scene}"))
}
