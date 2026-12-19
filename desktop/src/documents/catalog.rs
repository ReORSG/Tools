use super::{Editor, master, other_documents};
use crate::scene_catalog;
use std::path::Path;
use tools_platform::{path, read};
impl Editor {
    pub fn files(self, root: &Path) -> Result<Vec<String>, String> {
        match self {
            Self::Scene => scene_catalog::files(root),
            Self::Dictionary => Ok(Vec::new()),
            Self::Atlas => atlas_files(root),
            Self::Gacha => {
                let mut files = Vec::new();
                for folder in ["out/gacha", "assets/gacha"] {
                    let directory =
                        path::resolve(root, folder, false).map_err(|e| e.to_string())?;
                    if directory.is_dir() {
                        self.collect_files(&directory, folder, ".json", &mut files)?;
                    }
                }
                Ok(files)
            }
            Self::Character | Self::Skill | Self::Ability | Self::Tactics | Self::OfflineItem => {
                master::files(root, self)
            }
            Self::Quest => self.list_folder(root, "out/quest", ".json"),
            Self::Formation => self.list_folder(root, "out/data/formation", ".csv"),
            Self::QuestRoutes => self.list_folder(root, "out/data/quest", ".json"),
            Self::Motion => self.list_folder(root, "out", ".json"),
        }
    }

    fn list_folder(self, root: &Path, folder: &str, suffix: &str) -> Result<Vec<String>, String> {
        let directory = path::resolve(root, folder, false).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        if directory.exists() {
            self.collect_files(&directory, folder, suffix, &mut files)?;
        }
        Ok(files)
    }

    fn collect_files(
        self,
        directory: &Path,
        folder: &str,
        suffix: &str,
        files: &mut Vec<String>,
    ) -> Result<(), String> {
        const DOCUMENT_LIMIT: usize = 20_000;
        let entries = read::list(directory, &[suffix.into()], DOCUMENT_LIMIT, 0)
            .map_err(|e| e.to_string())?;
        files.extend(
            entries
                .iter()
                .filter_map(|entry| entry["path"].as_str())
                .map(|name| format!("{folder}/{name}"))
                .filter(|file| self.accepts(file)),
        );
        Ok(())
    }

    pub(super) fn accepts(self, file: &str) -> bool {
        match self {
            Self::Scene => scene_catalog::name(file).is_some(),
            Self::Quest => file.strip_prefix("out/quest/").is_some_and(|name| {
                name.strip_suffix(".json").is_some_and(|stem| {
                    !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_digit())
                })
            }),
            Self::Formation => file == "out/data/formation/formation.csv",
            Self::Gacha => matches!(
                file,
                "assets/gacha/gacha_normal_0.json"
                    | "assets/gacha/gacha_rare_0.json"
                    | "out/gacha/gacha_normal_0.json"
                    | "out/gacha/gacha_rare_0.json"
            ),
            Self::QuestRoutes => file == other_documents::ROUTES,
            Self::Motion => file
                .strip_prefix("out/")
                .is_some_and(|name| name.ends_with(".bmtproj.json") && !name.contains('/')),
            _ => master::name(self).is_some_and(|kind| {
                tools_core::tool_catalog::writable_master_path(kind, file)
                    || (kind != "offline_item"
                        && file
                            .strip_prefix(&format!("assets/data/{kind}/"))
                            .is_some_and(|name| !name.contains('/') && name.ends_with(".csv")))
            }),
        }
    }
}

fn atlas_files(root: &Path) -> Result<Vec<String>, String> {
    const ATLAS_LIMIT: usize = 250_000;
    let folder = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
    if !folder.exists() {
        return Ok(Vec::new());
    }
    read::list(
        &folder,
        &[".plist".into(), ".exportjson".into()],
        ATLAS_LIMIT,
        0,
    )
    .map(|files| {
        files
            .iter()
            .filter_map(|file| file["path"].as_str())
            .map(|file| format!("assets/{file}"))
            .collect()
    })
    .map_err(|e| e.to_string())
}
