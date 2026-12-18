use scene_logic::transition::SceneName;
use std::{collections::BTreeMap, path::Path};
use tools_platform::{path, read};

pub fn name(file: &str) -> Option<&str> {
    let relative = file.strip_prefix("out/scene/")?;
    if relative.split('/').count() > 33
        || relative.split('/').any(|part| {
            part.is_empty()
                || part.starts_with('.')
                || part.contains(['\\', ':', '\0', '<', '>', '"', '|', '?', '*'])
        })
    {
        return None;
    }
    let name = relative.rsplit('/').next()?.strip_suffix(".json")?;
    SceneName::new(name).map(SceneName::as_str)
}

pub fn destination(folder: &str, scene: &str) -> Result<String, String> {
    // These directory names are excluded by the workspace file enumeration.
    if folder.split('/').any(|part| {
        [
            "node_modules",
            "__pycache__",
            "venv",
            "build",
            "dist",
            "scene_generated",
        ]
        .contains(&part.to_ascii_lowercase().as_str())
    }) {
        return Err("このフォルダー名は編集用の一覧に使用できません。".into());
    }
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
    let entries =
        read::list(&directory, &[".json".into()], 20_001, 32).map_err(|e| e.to_string())?;
    if entries.len() > 20_000 {
        return Err("Sceneファイルが上限を超えています。".into());
    }
    Ok(entries
        .iter()
        .filter_map(|entry| entry["path"].as_str())
        .map(|relative| format!("out/scene/{relative}"))
        .filter(|file| name(file).is_some())
        .collect())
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
