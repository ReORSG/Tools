pub mod master;
use std::path::{Path, PathBuf};
use tools_platform::{path, read, write};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Scene,
    Quest,
    Formation,
    Character,
    Skill,
    Ability,
    Tactics,
    OfflineItem,
}

impl Editor {
    pub const ALL: [Self; 8] = [
        Self::Scene,
        Self::Quest,
        Self::Formation,
        Self::Character,
        Self::Skill,
        Self::Ability,
        Self::Tactics,
        Self::OfflineItem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Quest => "Quest",
            Self::Formation => "Formation",
            Self::Character => "Character",
            Self::Skill => "Skill",
            Self::Ability => "Ability",
            Self::Tactics => "Tactics",
            Self::OfflineItem => "Offline Item",
        }
    }

    pub fn files(self, root: &Path) -> Result<Vec<String>, String> {
        if master::name(self).is_some() {
            return master::files(root, self);
        }
        let folder = match self {
            Self::Scene => "out/scene",
            Self::Quest => "out/quest",
            Self::Formation => "out/data/formation",
            _ => unreachable!(),
        };
        let directory = path::resolve(root, folder, false).map_err(|e| e.to_string())?;
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let suffix = match self {
            Self::Scene | Self::Quest => ".json",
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

    fn accepts(self, file: &str) -> bool {
        match self {
            Self::Scene => file
                .strip_prefix("out/scene/")
                .and_then(|name| name.strip_suffix(".json"))
                .is_some_and(|name| scene_logic::transition::SceneName::new(name).is_some()),
            Self::Quest => file.strip_prefix("out/quest/").is_some_and(|name| {
                name.strip_suffix(".json").is_some_and(|stem| {
                    !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_digit())
                })
            }),
            Self::Formation => file == "out/data/formation/formation.csv",
            _ => master::name(self).is_some_and(|kind| {
                tools_core::tool_catalog::writable_master_path(kind, file)
                    || (kind != "offline_item"
                        && file
                            .strip_prefix(&format!("assets/data/{kind}/"))
                            .is_some_and(|name| !name.contains('/') && name.ends_with(".csv")))
            }),
        }
    }

    fn encode(self, root: &Path, file: &str, text: &str) -> Result<String, String> {
        match self {
            Self::Scene => {
                let name = file
                    .strip_prefix("out/scene/")
                    .and_then(|name| name.strip_suffix(".json"))
                    .and_then(scene_logic::transition::SceneName::new)
                    .ok_or("Invalid Scene name")?;
                let scene = scene_logic::document::SceneDocument::parse(text, name)?;
                scene
                    .prepare(scene_logic::window::OutputLimits::UNBOUNDED)
                    .map_err(|error| format!("{error:?}"))?;
                Ok(text.to_owned())
            }
            Self::Quest => {
                tools_core::quest::serialize(&tools_core::quest::parse(text.as_bytes())?)
            }
            Self::Formation => tools_core::formation::normalize(text, true, true),
            _ => master::encode(root, self, text),
        }
    }
}

pub struct Document {
    pub editor: Editor,
    pub file: String,
    pub text: String,
    original: String,
    hash: String,
    root: PathBuf,
}

impl Document {
    pub fn open(root: &Path, editor: Editor, file: &str) -> Result<Self, String> {
        if !editor.accepts(file) {
            return Err("Invalid editor path".into());
        }
        let bytes = read::read_at(root, file, write::MAX_WRITE).map_err(|e| e.to_string())?;
        let hash = read::digest(&bytes);
        let text = if master::name(editor).is_some() {
            tools_core::csv::decode(
                &bytes,
                editor == Editor::Character,
                tools_core::csv::MAX_BYTES,
            )?
        } else {
            String::from_utf8(bytes).map_err(|e| e.to_string())?
        };
        Ok(Self {
            editor,
            file: file.into(),
            original: text.clone(),
            text,
            hash,
            root: root.into(),
        })
    }

    pub fn writable(&self) -> bool {
        master::name(self.editor)
            .is_none_or(|kind| tools_core::tool_catalog::writable_master_path(kind, &self.file))
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn dirty(&self) -> bool {
        self.text != self.original
    }

    pub fn validate(&self) -> Result<(), String> {
        self.editor
            .encode(&self.root, &self.file, &self.text)
            .map(|_| ())
    }

    pub fn save(&mut self, stamp: &str) -> Result<(), String> {
        if self.editor == Editor::Scene {
            return Err("Scene resource validation is not yet connected to native save".into());
        }
        if !self.writable() {
            return Err("Read-only source file".into());
        }
        let content = self.editor.encode(&self.root, &self.file, &self.text)?;
        let result = write::atomic_write(
            &self.root,
            &self.file,
            content.as_bytes(),
            write::WritePolicy::Authored {
                expected: Some(&self.hash),
                overwrite: true,
                stamp,
            },
        )
        .map_err(|e| e.to_string())?;
        self.hash = result["sha256"]
            .as_str()
            .ok_or("Missing saved revision")?
            .into();
        self.original = content.clone();
        self.text = content;
        Ok(())
    }
}

/// UTC timestamp for the existing authored-file backup naming contract.
pub fn backup_stamp() -> Result<String, String> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let mut days = seconds / 86_400;
    let mut year = 1970;
    // Gregorian leap years are divisible by 4, except centuries not divisible by 400.
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let months = [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1;
    for length in months {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    // Split seconds since midnight into hours, minutes and seconds.
    Ok(format!(
        "{year:04}{month:02}{:02}_{:02}{:02}{:02}",
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    ))
}
