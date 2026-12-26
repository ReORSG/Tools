use scene_logic::asset::{AssetPath, PathUse};
use std::path::Path;

pub(crate) fn list_folder(
    root: &Path,
    folder: &str,
    allowed: &[&str],
    usage: PathUse,
) -> Result<Vec<(String, bool)>, String> {
    if folder != "assets" && !folder.starts_with("assets/") {
        return Err("Material directory must be inside assets".into());
    }
    let directory =
        tools_platform::path::resolve(root, folder, false).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let metadata = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid UTF-8 material name")?;
        if name.starts_with('.') || tools_platform::path::is_link(&metadata) {
            continue;
        }
        let file = format!("./{folder}/{name}");
        let Ok(path) = AssetPath::new(&file, usage) else {
            continue;
        };
        if metadata.is_dir() || metadata.is_file() && path.is_one_of(allowed) {
            entries.push((name, metadata.is_dir()));
        }
    }
    entries.sort_by_key(|(name, directory)| (!directory, name.to_lowercase(), name.clone()));
    Ok(entries)
}
