use scene_logic::transition::SceneName;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tools_platform::path;

pub fn name(file: &str) -> Option<&str> {
    scene_logic::index::scene_relative_name(file.strip_prefix("out/scene/")?).map(SceneName::as_str)
}

pub fn destination(folder: &str, scene: &str) -> Result<String, String> {
    let file = if folder.is_empty() {
        format!("out/scene/{scene}.json")
    } else {
        format!("out/scene/{folder}/{scene}.json")
    };
    if scene.contains('/') || name(&file).is_none() {
        return Err("無効なシーン名またはフォルダーです。".into());
    }
    Ok(file)
}

pub fn folder(file: &str) -> &str {
    file.strip_prefix("out/scene/")
        .and_then(|relative| relative.rsplit_once('/'))
        .map_or("", |(folder, _)| folder)
}

#[derive(Default)]
pub struct Listing {
    pub files: Vec<String>,
    pub folders: BTreeSet<String>,
}

pub fn listing(root: &Path) -> Result<Listing, String> {
    let directory = path::resolve(root, "out/scene", false).map_err(|e| e.to_string())?;
    let mut listing = Listing::default();
    listing.folders.insert(String::new());
    if !directory.exists() {
        return Ok(listing);
    }
    let mut pending = vec![directory.clone()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let metadata = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if path::is_link(&metadata) {
                return Err("Sceneフォルダーのリンクは許可されません。".into());
            }
            if metadata.is_dir() {
                let relative =
                    path::relative(&directory, &entry.path()).map_err(|e| e.to_string())?;
                if destination(&relative, "a").is_ok() {
                    listing.folders.insert(relative);
                }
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
            listing.files.push(file);
        }
    }
    listing.files.sort();
    Ok(listing)
}

pub fn files(root: &Path) -> Result<Vec<String>, String> {
    Ok(listing(root)?.files)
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
    let file = format!("out/scene/{scene}.json");
    if path::resolve(root, &file, false)
        .map_err(|error| error.to_string())?
        .is_file()
    {
        Ok(file)
    } else {
        Err(format!("Sceneが見つかりません: {scene}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Editor};
    use std::fs;

    #[test]
    fn new_scene_can_be_saved_in_a_new_empty_folder_and_listed_immediately() {
        let root =
            std::env::temp_dir().join(format!("tools-desktop-new-scene-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let initial = listing(&root).unwrap();
        assert!(initial.files.is_empty());
        fs::create_dir_all(root.join("out/scene/quest/new_folder")).unwrap();
        let empty = listing(&root).unwrap();
        assert!(empty.folders.contains("quest"));
        assert!(empty.folders.contains("quest/new_folder"));
        assert!(empty.files.is_empty());
        let mut document =
            Document::new_document(&root, Editor::Scene, "quest/new_folder/sample").unwrap();
        document.save("20261223_000000").unwrap();
        assert!(!document.dirty());
        let file = "out/scene/quest/new_folder/sample.json";
        assert_eq!(listing(&root).unwrap().files, vec![file]);
        assert!(Document::new_document(&root, Editor::Scene, "quest/new_folder/sample").is_err());
        assert!(Document::open(&root, Editor::Scene, file).is_ok());
        fs::remove_dir_all(root).unwrap();
    }
}
