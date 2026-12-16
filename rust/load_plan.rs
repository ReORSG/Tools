use scene_logic::{
    asset::{AssetPath, ImageSource, PathError, PathUse, TextureStorage},
    audio::{BgmSelection, BgmTarget, select_bgm},
    document::{
        ButtonState, RepeatEdges, SceneDocument, VisualError, VisualSources, button_appearance,
        button_transitions, image_source, visual_sources,
    },
    edit::{AssetRef, Kind},
    layout::SceneLayout,
    loading::{Priority, Stage},
    migration::CURRENT_SCENE_VERSION,
    transition::{Controller, Identity, SceneName},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn scene_asset_path(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let authored = request["path"].as_str().ok_or("Missing Scene asset path")?;
    let relative = authored.strip_prefix("./").unwrap_or(authored);
    let logical = format!("./{relative}");
    let path = checked_asset_path(&logical).map_err(|error| format!("{error:?}"))?;
    serde_json::to_string(&format!("assets/{}", path.relative())).map_err(|error| error.to_string())
}

pub fn scene_asset_path_errors(input: &str) -> Result<String, String> {
    let paths: Vec<String> = scene_logic::json::parse(input)?;
    let errors: Vec<_> = paths
        .iter()
        .map(|path| {
            checked_asset_path(path)
                .err()
                .map(|error| format!("{error:?}"))
        })
        .collect();
    serde_json::to_string(&errors).map_err(|error| error.to_string())
}

fn checked_asset_path(path: &str) -> Result<AssetPath<'_>, PathError> {
    AssetPath::new(path, PathUse::Authoring)
}

pub fn scene_image_source_errors(input: &str) -> Result<String, String> {
    let sources: Vec<Value> = scene_logic::json::parse(input)?;
    let errors: Vec<_> = sources
        .iter()
        .map(|source| {
            image_source(source, PathUse::Authoring, false)
                .err()
                .filter(|error| !matches!(error, VisualError::Path(PathError::Generated)))
                .map(|error| format!("{error:?}"))
        })
        .collect();
    serde_json::to_string(&errors).map_err(|error| error.to_string())
}

pub fn diagnostics(input: &str) -> Result<String, String> {
    let document: SceneDocument = scene_logic::json::parse(input)?;
    let layout = document.layout().map_err(|error| format!("{error:?}"))?;
    Ok(diagnostics_for_layout(&document, &layout)?.to_string())
}

pub fn diagnostics_for_layout(
    document: &SceneDocument,
    layout: &SceneLayout<'_, Value>,
) -> Result<Value, String> {
    let name = SceneName::new(&document.scene)
        .filter(|_| document.version == CURRENT_SCENE_VERSION)
        .ok_or("Invalid runtime Scene name")?;
    let transition_issue = button_transitions(layout)
        .err()
        .map(|(reference, error)| json!({"reference": reference.as_str(), "reason": format!("{error:?}")}));
    let graph = document
        .visibility_graph(layout)
        .map_err(|error| format!("{error:?}"))?;
    let empty = BTreeSet::new();
    let visible = graph.visibility(&graph.initial_on(), &BTreeMap::new());
    let bgm_references = layout
        .nodes
        .keys()
        .filter(|reference| reference.parts().0 == Kind::Bgm)
        .map(AssetRef::as_str)
        .collect();
    let bgm = match select_bgm(&bgm_references, BgmSelection::Automatic) {
        Ok(BgmTarget::Play(reference)) => Some(reference),
        Ok(BgmTarget::Keep | BgmTarget::Silence) => None,
        Err(error) => return Err(format!("{error:?}")),
    };
    let ticket = Controller::default()
        .begin(
            name,
            Identity {
                build: "Tools validation",
                dictionary_generation: 0,
            },
        )
        .map_err(|error| format!("{error:?}"))?;
    let plan = document
        .diagnostic_load_plan(layout, &ticket, Stage::Initial, &visible.nodes, &empty, bgm)
        .map_err(|error| format!("{error:?}"))?;
    let checks: Vec<_> = plan
        .resources()
        .iter()
        .filter_map(|(path, resource)| {
            let references: BTreeSet<_> = resource
                .uses
                .iter()
                .filter(|usage| usage.priority != Priority::OnDemand)
                .map(|usage| usage.reference)
                .collect();
            if references.is_empty() {
                return None;
            }
            let required = resource.priority() == Priority::Required;
            let mut check = json!({"path": path, "required": required, "references": references});
            if required {
                let required_references: BTreeSet<_> = resource
                    .uses
                    .iter()
                    .filter(|usage| usage.priority == Priority::Required)
                    .map(|usage| usage.reference)
                    .collect();
                let prefetch: Vec<_> = references.difference(&required_references).collect();
                if !prefetch.is_empty() {
                    check["prefetch_references"] = json!(prefetch);
                }
            }
            let mut sprites = BTreeMap::<_, BTreeSet<_>>::new();
            let mut storage_modes = BTreeMap::<_, BTreeSet<_>>::new();
            for &reference in &references {
                let asset = AssetRef::parse(reference)?;
                for source in binding_images(asset.parts().0, layout.nodes[&asset].data) {
                    if let ImageSource::PlistSprite {
                        path: plist,
                        sprite,
                        texture,
                    } = source
                        && plist.relative() == *path
                    {
                        sprites.entry(sprite).or_default().insert(reference);
                        if let Some(mode) = texture {
                            let name = match mode {
                                TextureStorage::Embedded => "embedded",
                                TextureStorage::External => "external",
                            };
                            storage_modes.entry(name).or_default().insert(reference);
                        }
                    }
                }
            }
            if !sprites.is_empty() {
                check["sprites"] = json!(sprites);
            }
            if !storage_modes.is_empty() {
                check["texture_storage"] = json!(storage_modes);
            }
            Some(check)
        })
        .collect();
    let dependency_issues: Vec<_> = plan
        .issues
        .iter()
        .map(|issue| format!("{issue:?}"))
        .collect();
    Ok(
        json!({"resources": checks, "transition_issue": transition_issue,
        "dependency_issues": dependency_issues}),
    )
}

fn binding_images(kind: Kind, data: &Value) -> Vec<ImageSource<'_>> {
    let usage = PathUse::Runtime;
    if kind == Kind::Button {
        let Ok(button) = button_appearance(data, usage) else {
            return Vec::new();
        };
        let mut images = Vec::new();
        for state in [button.idle, button.pressed] {
            images.push(state.primary());
            if let ButtonState::Repeated(repeat) = state {
                images.push(repeat.repeat);
                if let RepeatEdges::Separate { right } = repeat.edges {
                    images.push(right);
                }
            }
        }
        return images;
    }
    match visual_sources(kind, data, usage) {
        Ok(Some(VisualSources::Image(image))) => vec![image],
        Ok(Some(VisualSources::Toggle { off, on })) => vec![off, on],
        _ => Vec::new(),
    }
}
