pub mod master;
pub mod other_documents;
pub mod plist;
pub mod quest_generation;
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
    Gacha,
    QuestRoutes,
    Motion,
    Dictionary,
    Atlas,
}

impl Editor {
    pub const ALL: [Self; 13] = [
        Self::Scene,
        Self::Quest,
        Self::Formation,
        Self::Character,
        Self::Skill,
        Self::Ability,
        Self::Tactics,
        Self::OfflineItem,
        Self::Gacha,
        Self::QuestRoutes,
        Self::Motion,
        Self::Dictionary,
        Self::Atlas,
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
            Self::Gacha => "Gacha",
            Self::QuestRoutes => "Quest Routes",
            Self::Motion => "Motion",
            Self::Dictionary => "Dictionary",
            Self::Atlas => "Atlas",
        }
    }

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

    fn accepts(self, file: &str) -> bool {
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

    fn encode(self, root: &Path, file: &str, text: &str) -> Result<String, String> {
        match self {
            Self::Scene => {
                let scene = parse_scene(text.as_bytes(), None)?;
                crate::scene::validate(root, &scene, file)?;
                crate::scene::encode_scene(root, text)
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
    hash: Option<String>,
    pub reference: Option<(String, String)>,
    undo: Vec<String>,
    redo: Vec<String>,
    root: PathBuf,
}

impl Document {
    pub fn open_or_new_fixed(root: &Path, editor: Editor, name: &str) -> Result<Self, String> {
        let file = match editor {
            Editor::Gacha => {
                let logical = tools_core::tool_catalog::gacha_path(name, 0)?;
                let output = logical.replacen("assets/", "out/", 1);
                if path::resolve(root, &output, false)
                    .map_err(|e| e.to_string())?
                    .is_file()
                {
                    output
                } else {
                    logical
                }
            }
            Editor::QuestRoutes => other_documents::ROUTES.to_owned(),
            Editor::Formation => "out/data/formation/formation.csv".to_owned(),
            _ => return Err("Invalid fixed editor path".into()),
        };
        if path::resolve(root, &file, false)
            .map_err(|e| e.to_string())?
            .exists()
        {
            return Self::open(root, editor, &file);
        }
        if editor == Editor::Formation {
            let formation = serde_json::from_value(serde_json::json!([{ "id":1,"name":"フォーメーション 1","description":"","positions":[] }])).map_err(|e| e.to_string())?;
            return Self::create(
                root,
                editor,
                &file,
                tools_core::formation::editor_csv(formation, false)?,
            );
        }
        Self::new_document(root, editor, name)
    }
    pub fn open(root: &Path, editor: Editor, file: &str) -> Result<Self, String> {
        if !editor.accepts(file) {
            return Err("Invalid editor path".into());
        }
        let bytes = read::read_at(root, file, write::MAX_WRITE).map_err(|e| e.to_string())?;
        let hash = read::digest(&bytes);
        let mut text = if master::name(editor).is_some() {
            tools_core::csv::decode(
                &bytes,
                editor == Editor::Character,
                tools_core::csv::MAX_BYTES,
            )?
        } else {
            String::from_utf8(bytes).map_err(|e| e.to_string())?
        };
        if editor == Editor::Scene {
            let value = tools_core::json::parse(text.as_bytes(), write::MAX_WRITE)?;
            if value["version"].as_u64()
                != Some(u64::from(scene_logic::migration::CURRENT_SCENE_VERSION))
            {
                return Err("Scene version 2 is required".into());
            }
            text = serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?;
        }
        Ok(Self {
            editor,
            file: file.into(),
            original: text.clone(),
            text,
            hash: Some(hash),
            reference: Self::initial_reference(root, editor)?,
            undo: Vec::new(),
            redo: Vec::new(),
            root: root.into(),
        })
    }

    pub fn new_document(root: &Path, editor: Editor, name: &str) -> Result<Self, String> {
        if editor == Editor::Scene {
            let (folder, name) = name.rsplit_once('/').unwrap_or(("", name));
            let file = scene_catalog::destination(folder, name)?;
            let name = scene_catalog::name(&file).ok_or("Invalid Scene name")?;
            if scene_catalog::catalogue(root, None)?.contains_key(name) {
                return Err(format!("Scene名が重複しています: {name}"));
            }
            let value = serde_json::json!({"version":scene_logic::migration::CURRENT_SCENE_VERSION,"scene":name,"assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]});
            return Self::create(
                root,
                editor,
                &file,
                serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
            );
        }
        let (file, value) = match editor {
            Editor::Scene => unreachable!(),
            Editor::Quest => (
                format!("out/quest/{name}.json"),
                tools_core::quest::empty_quest(),
            ),
            Editor::Gacha => (
                tools_core::tool_catalog::gacha_path(name, 0)?,
                serde_json::json!({"R":[],"SR":[],"SSR":[],"UR":[]}),
            ),
            Editor::QuestRoutes => (other_documents::ROUTES.into(), serde_json::json!({})),
            Editor::Motion => {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_nanos();
                let ids = (0..6)
                    .map(|i| {
                        tools_core::resource::sha256(
                            format!("{stamp}:{}:{i}", std::process::id()).as_bytes(),
                        )[..32]
                            .to_owned()
                    })
                    .collect();
                (
                    format!("out/{name}.bmtproj.json"),
                    tools_core::motion_edit::new_project(ids)?,
                )
            }
            _ => return Err("Select an authoring editor".into()),
        };
        Self::create(
            root,
            editor,
            &file,
            serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
        )
    }

    pub fn create(root: &Path, editor: Editor, file: &str, text: String) -> Result<Self, String> {
        if !editor.accepts(file)
            || master::name(editor)
                .is_some_and(|kind| !tools_core::tool_catalog::writable_master_path(kind, file))
        {
            return Err("Invalid output path".into());
        }
        if path::resolve(root, file, false)
            .map_err(|e| e.to_string())?
            .exists()
        {
            return Err("Destination already exists".into());
        }
        Ok(Self {
            editor,
            file: file.into(),
            original: text.clone(),
            text,
            hash: None,
            reference: Self::initial_reference(root, editor)?,
            root: root.into(),
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn remember(&mut self, previous: String) {
        if previous != self.text {
            self.redo.clear();
            self.undo.push(previous);
            // Retain history within the same byte budget as one authored document.
            while self.undo.iter().map(String::len).sum::<usize>() > write::MAX_WRITE {
                self.undo.remove(0);
            }
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.text, previous));
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.text, next));
        }
    }

    pub fn writable(&self) -> bool {
        master::name(self.editor)
            .is_none_or(|kind| tools_core::tool_catalog::writable_master_path(kind, &self.file))
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn dirty(&self) -> bool {
        self.hash.is_none() || self.text != self.original
    }

    fn initial_reference(root: &Path, editor: Editor) -> Result<Option<(String, String)>, String> {
        if editor == Editor::QuestRoutes
            && let Some(file) = scene_catalog::catalogue(root, None)?.remove("quest/quest_select")
        {
            return Ok(Some((
                file.clone(),
                read::hash_at(root, &file).map_err(|e| e.to_string())?,
            )));
        }
        Ok(None)
    }
    pub fn set_master(&mut self, file: &str) -> Result<(), String> {
        if self.editor != Editor::Gacha || !Editor::Character.accepts(file) {
            return Err("Invalid Character Master reference".into());
        }
        let hash = read::hash_at(&self.root, file).map_err(|e| e.to_string())?;
        self.reference = Some((file.into(), hash));
        Ok(())
    }
    fn encoded(&self) -> Result<String, String> {
        match self.editor {
            Editor::Gacha => {
                other_documents::gacha_encode(&self.root, &self.text, self.reference.as_ref())
            }
            Editor::QuestRoutes => {
                other_documents::route_encode(&self.root, &self.text, self.reference.as_ref())
            }
            Editor::Motion => other_documents::motion_encode(&self.root, &self.text),
            Editor::Scene => self.editor.encode(
                &self.root,
                &self.file,
                &scene_graph::rewrite_own_references(&self.text, &self.file)?,
            ),
            _ => self.editor.encode(&self.root, &self.file, &self.text),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.encoded().map(|_| ())
    }

    fn draft_tool(&self) -> Option<&'static str> {
        match self.editor {
            Editor::Scene => Some("scene"),
            Editor::Quest => Some("quest"),
            Editor::Motion => Some("motion"),
            Editor::Formation => Some("formation"),
            _ => None,
        }
    }
    pub fn supports_draft(&self) -> bool {
        self.draft_tool().is_some()
    }
    fn draft_path(&self) -> Result<String, String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        Ok(format!(
            "out/{}",
            tools_core::drafts::name(tool, &self.file)?
        ))
    }
    pub fn save_draft(&self) -> Result<(), String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        let value = if self.editor == Editor::Formation {
            serde_json::json!({"formations":tools_core::formation::editor_import_draft(&self.text)?})
        } else {
            tools_core::json::parse(self.text.as_bytes(), tools_core::drafts::MAX_BYTES)?
        };
        let stamp = backup_stamp()?;
        let timestamp = format!(
            "{}-{}-{}T{}:{}:{}+00:00",
            &stamp[0..4],
            &stamp[4..6],
            &stamp[6..8],
            &stamp[9..11],
            &stamp[11..13],
            &stamp[13..15]
        );
        let plan =
            tools_core::drafts::create(tool, &self.file, &value, self.hash.as_deref(), &timestamp)?;
        let bytes = plan["content"]
            .as_str()
            .ok_or("Missing draft content")?
            .as_bytes();
        write::atomic_write(
            &self.root,
            &self.draft_path()?,
            bytes,
            write::WritePolicy::Recovery,
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn restore_draft(&mut self) -> Result<(), String> {
        let tool = self.draft_tool().ok_or("Drafts not supported")?;
        let bytes = read::read_at(
            &self.root,
            &self.draft_path()?,
            tools_core::drafts::MAX_BYTES,
        )
        .map_err(|e| e.to_string())?;
        let value = tools_core::drafts::load(&bytes, tool, &self.file)?;
        if value["source_sha256"].as_str() != self.hash.as_deref() {
            return Err("Draft source changed; reload and verify the original file".into());
        }
        let text = if self.editor == Editor::Formation {
            let rows = serde_json::from_value(value["data"]["formations"].clone())
                .map_err(|e| e.to_string())?;
            let text = tools_core::formation::editor_csv(rows, true)?;
            tools_core::formation::editor_import_draft(&text)?;
            text
        } else {
            serde_json::to_string_pretty(&value["data"]).map_err(|e| e.to_string())?
        };
        let previous = std::mem::replace(&mut self.text, text);
        self.remember(previous);
        Ok(())
    }
    pub fn has_draft(&self) -> Result<bool, String> {
        Ok(path::resolve(&self.root, &self.draft_path()?, false)
            .map_err(|error| error.to_string())?
            .is_file())
    }
    pub fn discard_draft(&self) -> Result<(), String> {
        write::remove_recovery(&self.root, &self.draft_path()?).map_err(|e| e.to_string())
    }

    pub fn save(&mut self, stamp: &str) -> Result<(), String> {
        self.save_to(stamp, None)
    }

    pub fn relocate_scene(&mut self, folder: &str, name: &str, stamp: &str) -> Result<(), String> {
        if self.editor != Editor::Scene {
            return Err("Scene専用の操作です。".into());
        }
        let destination = scene_catalog::destination(folder, name)?;
        let mut value = tools_core::json::parse(self.text.as_bytes(), write::MAX_WRITE)?;
        value["scene"] =
            serde_json::json!(scene_catalog::name(&destination).ok_or("Invalid Scene name")?);
        let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
        let previous = std::mem::replace(&mut self.text, text);
        let previous_file = self.file.clone();
        let previous_hash = self.hash.clone();
        match self.save_to(stamp, Some(destination)) {
            Ok(()) => {
                self.undo.clear();
                self.redo.clear();
                Ok(())
            }
            Err(error) => {
                if self.file == previous_file && self.hash == previous_hash {
                    self.text = previous;
                }
                Err(error)
            }
        }
    }

    fn save_to(&mut self, stamp: &str, requested: Option<String>) -> Result<(), String> {
        if !self.writable() {
            return Err("Read-only source file".into());
        }
        let _scene_lock = if self.editor == Editor::Scene {
            Some(write::lock_scene_catalogue(&self.root).map_err(|e| e.to_string())?)
        } else {
            None
        };
        if self.editor == Editor::Scene {
            write::recover_scene_rename(&self.root).map_err(|error| error.to_string())?;
        }
        let content = self.encoded()?;
        let editor_text = if self.editor == Editor::Scene {
            let value = tools_core::json::parse(content.as_bytes(), write::MAX_WRITE)?;
            serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
        } else {
            content.clone()
        };
        let destination = if self.editor == Editor::Scene {
            let scene = parse_scene(content.as_bytes(), None)?;
            let (folder, name) = scene.scene.rsplit_once('/').unwrap_or(("", &scene.scene));
            requested.unwrap_or(scene_catalog::destination(folder, name)?)
        } else {
            self.file.clone()
        };
        let previous_draft = if self.supports_draft() {
            Some(self.draft_path()?)
        } else {
            None
        };
        let relocated = destination != self.file;
        let result = if relocated && let Some(expected) = self.hash.as_deref() {
            let rewrites = scene_graph::rename_references(&self.root, &self.file, &destination)?;
            write::rename_scene(
                &self.root,
                &self.file,
                &destination,
                content.as_bytes(),
                expected,
                stamp,
                &rewrites,
            )
        } else {
            write::atomic_write(
                &self.root,
                &destination,
                content.as_bytes(),
                write::WritePolicy::Authored {
                    expected: self.hash.as_deref(),
                    overwrite: self.hash.is_some(),
                },
            )
        }
        .map_err(|e| e.to_string())?;
        self.file = destination;
        self.hash = Some(
            result["sha256"]
                .as_str()
                .ok_or("Missing saved revision")?
                .into(),
        );
        self.original = editor_text.clone();
        self.text = editor_text;
        if self.editor == Editor::Scene {
            scene_graph::after_save(&self.root, &self.file, content.as_bytes(), relocated)
                .map_err(|error| {
                    format!("Sceneは保存されましたが、参照グラフの更新に失敗しました: {error}")
                })?;
        }
        if let Some(path) = previous_draft {
            write::remove_recovery(&self.root, &path).map_err(|e| e.to_string())?;
        }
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

/// tools_core enables serde_json arbitrary_precision in this binary. Parse exact
/// numeric tokens at the host boundary before calling the shared Scene model.
pub fn parse_scene(
    bytes: &[u8],
    name: Option<&str>,
) -> Result<scene_logic::document::SceneDocument, String> {
    let value = tools_core::json::parse(bytes, tools_platform::read::MAX_READ)?;
    scene_logic::document::SceneDocument::from_value(value, name)
}
pub fn parse_export(
    bytes: &[u8],
    limit: usize,
) -> Result<scene_logic::export::ExportDocument, String> {
    let value = tools_core::json::parse(bytes, limit)?;
    scene_logic::export::ExportDocument::from_value(value).map_err(|e| format!("{e:?}"))
}

mod scenes;
pub use scenes::{scene, scene_catalog, scene_graph};

mod distribution;
pub use distribution::{dictionary, publication};
