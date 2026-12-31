use super::{Document, Editor, master, quest_routes};
use crate::scene_catalog;
use std::path::Path;
use tools_platform::{path, read, write};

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
            Editor::QuestRoutes => quest_routes::ROUTES.to_owned(),
            Editor::Formation => tools_core::tool_catalog::FORMATION_PATH.to_owned(),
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
            let resolved = crate::resolve_wire_scene(root, value)?;
            text = serde_json::to_string_pretty(&resolved).map_err(|error| error.to_string())?;
        }
        Ok(Self {
            editor,
            file: file.into(),
            original: text.clone(),
            text,
            hash: Some(hash),
            reference: Self::initial_reference(root, editor)?,
            history: Default::default(),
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
            Editor::Quest => {
                let name = name.trim();
                let id = if name.is_empty() {
                    let (index, _) = tools_platform::invoke(
                        &serde_json::json!({"root":root,"operation":"quest_index"}),
                        std::io::empty(),
                    )
                    .map_err(|error| error.to_string())?;
                    index["next_id"]
                        .as_u64()
                        .ok_or("空いているクエストIDがありません。")?
                } else {
                    tools_core::quest_index::parse_file_name(&format!("{name}.json"))
                        .ok_or("クエストIDは半角数字で入力してください。")?
                        .into()
                };
                (
                    format!("out/quest/{id}.json"),
                    tools_core::quest::empty_quest(),
                )
            }
            Editor::Gacha => {
                let mut table = serde_json::json!({"R":[],"SR":[],"SSR":[],"UR":[]});
                let file = if let Some((kind, id)) = name.split_once('/') {
                    let file = format!("out/gacha/gacha_{kind}_{id}.json");
                    if !tools_core::gacha::table_id(&file).is_some_and(|id| id > 0) {
                        return Err("期間限定ガチャには1以上のIDが必要です。".into());
                    }
                    table["start_date"] = serde_json::Value::from("");
                    table["duration_days"] = serde_json::Value::Null;
                    file
                } else {
                    tools_core::tool_catalog::gacha_path(name, 0)?
                };
                (file, table)
            }
            Editor::QuestRoutes => (quest_routes::ROUTES.into(), serde_json::json!({})),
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
            history: Default::default(),
        })
    }
}
