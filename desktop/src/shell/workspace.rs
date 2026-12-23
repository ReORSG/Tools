use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const NATIVE_PREFERENCES: &str = "out/.development_tool_suite/native_workspace.json";
const LEGACY_PREFERENCES: &str = "out/.development_tool_suite/ui_preferences.json";
const PREFERENCE_LIMIT: usize = 64 * 1024;

pub fn preferences(root: &Path) -> Result<Value, String> {
    let default = json!({"version":1,"tool":"home","files":{},"scene_folder":"","navigation":true,"file_panel":true});
    match tools_platform::read::read_at(root, NATIVE_PREFERENCES, PREFERENCE_LIMIT) {
        Ok(bytes) => {
            let value = tools_core::json::parse(&bytes, PREFERENCE_LIMIT)?;
            if value["version"] != 1 || !value["files"].is_object() {
                return Err("作業画面の設定が不正です。".into());
            }
            Ok(value)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut result = default;
            if let Ok(bytes) =
                tools_platform::read::read_at(root, LEGACY_PREFERENCES, PREFERENCE_LIMIT)
                && let Ok(value) = tools_core::json::parse(&bytes, PREFERENCE_LIMIT)
                && let Some(tool) = value["last_tool"].as_str()
            {
                result["tool"] = json!(match tool {
                    "scene" => "Scene",
                    "quest" => "Quest",
                    "formation" => "Formation",
                    "character" => "Character",
                    "skillmaster" => "Skill",
                    "abilitymaster" => "Ability",
                    "tacticsmaster" => "Tactics",
                    "offline_itemmaster" => "Offline Item",
                    "gacha" => "Gacha",
                    "quest_routes" => "Quest Routes",
                    "motion" => "Motion",
                    "dictionary" => "Dictionary",
                    "atlas" => "Atlas",
                    _ => "home",
                });
            }
            Ok(result)
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn save_preferences(root: &Path, value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
    if bytes.len() > PREFERENCE_LIMIT {
        return Err("作業画面の設定が上限を超えています。".into());
    }
    tools_platform::write::atomic_write(
        root,
        NATIVE_PREFERENCES,
        &bytes,
        tools_platform::write::WritePolicy::Recovery,
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

const FIXED_FOLDERS: &[&str] = &[
    "assets",
    "out",
    "out/data",
    "out/assets/data/formation",
    "out/dict",
    "out/scene",
    "out/quest",
];

pub fn application_root(executable: &Path, source_root: &Path) -> PathBuf {
    let directory = executable.parent().unwrap_or(source_root);
    if directory.join("docs/architecture.md").is_file() {
        return directory.to_owned();
    }
    if let Some(root) = directory.parent().and_then(Path::parent)
        && directory
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "native")
    {
        return root.to_owned();
    }
    if source_root.join("desktop/Cargo.toml").is_file() {
        return source_root.to_owned();
    }
    directory.to_owned()
}

pub fn prepare(root: &Path) -> Result<PathBuf, String> {
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    for folder in FIXED_FOLDERS {
        let destination = tools_platform::path::resolve(&root, folder, false)
            .map_err(|error| format!("{folder}: {error}"))?;
        std::fs::create_dir_all(destination).map_err(|error| format!("{folder}: {error}"))?;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packaged_application_uses_its_own_fixed_folders() {
        let root =
            std::env::temp_dir().join(format!("tools-fixed-workspace-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/architecture.md"), "fixture").unwrap();
        let actual = application_root(&root.join("tools-desktop.exe"), Path::new("unused-source"));
        assert_eq!(actual, root);
        let prepared = prepare(&actual).unwrap();
        assert!(
            FIXED_FOLDERS
                .iter()
                .all(|folder| prepared.join(folder).is_dir())
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
