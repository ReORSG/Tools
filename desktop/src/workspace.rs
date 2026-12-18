use std::path::{Path, PathBuf};

const FIXED_FOLDERS: &[&str] = &[
    "assets",
    "out",
    "out/data",
    "out/data/formation",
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
