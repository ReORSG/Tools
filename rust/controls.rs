use scene_logic::bindings::{BindingError, Control, Controls, InteractiveKind};
use scene_logic::document::{Assets, SceneDocument, Ui};
use scene_logic::migration::{DocumentUpgradeError, upgrade_document_with_limit};
use std::collections::{BTreeMap, BTreeSet};

pub fn quest_scene_buttons(input: &str, limit: usize) -> Result<String, String> {
    // The shared v2 pass-through parser checks duplicate keys at the Tools file limit.
    let (mut document, upgraded) =
        upgrade_document_with_limit(input, limit).map_err(|error| match error {
            DocumentUpgradeError::Json(error) if error.starts_with("duplicate JSON key") => {
                format!("SceneのJSONキーが重複しています。 {error}")
            }
            other => format!("{other:?}"),
        })?;
    if upgraded || document["scene"] != "quest_select" {
        return Err("quest_selectのScene v2原本が必要です。".into());
    }
    let ui = document["assets"]["ui"]
        .as_object_mut()
        .ok_or("quest_selectのボタン定義が不正です。")?;
    let button = serde_json::from_value(
        ui.remove("button")
            .ok_or("quest_selectのボタン定義が不正です。")?,
    )
    .map_err(|error| error.to_string())?;
    let toggle = ui
        .remove("toggle button")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let scene = SceneDocument {
        version: 2,
        scene: "quest_select".to_owned(),
        assets: Assets {
            bgm: BTreeMap::new(),
            se: BTreeMap::new(),
            background: BTreeMap::new(),
            animation: BTreeMap::new(),
            ui: Ui {
                image: BTreeMap::new(),
                button,
                toggle,
                window: BTreeMap::new(),
            },
        },
        asset_order: Vec::new(),
        critical: Vec::new(),
        prefetch: Vec::new(),
        scroll_groups: BTreeMap::new(),
    };
    let controls = scene
        .control_index()
        .map_err(|error| format!("{error:?}"))?;
    let names = controls.button_names();
    serde_json::to_string(&[names.unique, names.ambiguous]).map_err(|error| error.to_string())
}

pub fn classify_buttons(input: &str) -> Result<String, String> {
    let identifiers: Vec<String> =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let controls = Controls::new(identifiers.iter().map(|name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }));
    let mut unique = Vec::new();
    let mut ambiguous = Vec::new();
    for name in identifiers
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
    {
        // Query the same lookup that checks authored external bindings.
        let classification = match controls.external_mapping([(name, ())], |_| true) {
            Ok(_) => &mut unique,
            Err(BindingError::AmbiguousControl(_)) => &mut ambiguous,
            Err(error) => return Err(format!("{error:?}")),
        };
        classification.push(name);
    }
    serde_json::to_string(&[unique, ambiguous]).map_err(|error| error.to_string())
}

pub fn validate_routes(input: &str) -> Result<String, String> {
    type RouteRequest = (Vec<(String, u32)>, Vec<String>, BTreeSet<u32>);
    let (rows, buttons, known): RouteRequest =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let controls = Controls::new(buttons.iter().map(|name| Control {
        name,
        kind: InteractiveKind::Button,
        root: false,
        has_transition: false,
    }));
    let mut references = BTreeSet::new();
    if let Some((name, _)) = rows
        .iter()
        .find(|(name, _)| !references.insert(name.as_str()))
    {
        return Err(format!("{:?}", BindingError::DuplicateKey(name)));
    }
    let mut issues = Vec::new();
    for (index, (name, target)) in rows.iter().enumerate() {
        let target = *target;
        let exists = known.contains(&target);
        match controls.external_mapping([(name.as_str(), target)], |target| known.contains(target))
        {
            Ok(_) => {}
            Err(BindingError::MissingControl(_) | BindingError::AmbiguousControl(_)) => {
                issues.push((index, "button"));
                if !exists {
                    issues.push((index, "quest"));
                }
            }
            Err(BindingError::UnknownExternalTarget(_)) => issues.push((index, "quest")),
            Err(error) => return Err(format!("{error:?}")),
        }
        if issues.len() >= 20 {
            break;
        }
    }
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}
