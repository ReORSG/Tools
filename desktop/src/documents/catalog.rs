use super::{Editor, master, other_documents};
use crate::scene_catalog;
use std::path::Path;
use tools_platform::{path, read};
impl Editor {
    pub fn files(self, root: &Path) -> Result<Vec<String>, String> {
        if self == Self::Scene {
            return scene_catalog::files(root);
        }
        if self == Self::Atlas {
            let folder = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
            if !folder.exists() {
                return Ok(Vec::new());
            }
            return read::list(
                &folder,
                &[".plist".into(), ".exportjson".into()],
                250_000,
                0,
            )
            .map(|files| {
                files
                    .iter()
                    .filter_map(|file| file["path"].as_str())
                    .map(|file| format!("assets/{file}"))
                    .collect()
            })
            .map_err(|e| e.to_string());
        }
        if self == Self::Dictionary {
            return Ok(Vec::new());
        }
        if self == Self::Gacha {
            let mut files = Vec::new();
            for folder in ["out/gacha", "assets/gacha"] {
                let directory = path::resolve(root, folder, false).map_err(|e| e.to_string())?;
                if directory.is_dir() {
                    for entry in read::list(&directory, &[".json".into()], 20_000, 0)
                        .map_err(|e| e.to_string())?
                    {
                        if let Some(name) = entry["path"].as_str() {
                            let file = format!("{folder}/{name}");
                            if self.accepts(&file) {
                                files.push(file);
                            }
                        }
                    }
                }
            }
            return Ok(files);
        }
        if master::name(self).is_some() {
            return master::files(root, self);
        }
        let folder = match self {
            Self::Scene => "out/scene",
            Self::Quest => "out/quest",
            Self::Formation => "out/data/formation",
            Self::Gacha => "assets/gacha",
            Self::QuestRoutes => "out/data/quest",
            Self::Motion => "out",
            _ => unreachable!(),
        };
        let directory = path::resolve(root, folder, false).map_err(|e| e.to_string())?;
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let suffix = match self {
            Self::Scene | Self::Quest | Self::Gacha | Self::QuestRoutes | Self::Motion => ".json",
            _ => ".csv",
        };
        let files =
            read::list(&directory, &[suffix.into()], 20_000, 0).map_err(|e| e.to_string())?;
        Ok(files
            .iter()
            .filter_map(|v| v["path"].as_str())
            .map(|name| format!("{folder}/{name}"))
            .filter(|name| self.accepts(name))
            .collect())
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
