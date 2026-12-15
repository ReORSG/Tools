use scene_logic::{
    asset::{AssetPath, PathError, PathUse},
    audio::BgmSelection,
    document::{
        AudioBindings, AudioSelection, SceneDocument, VisualError, button_transitions, image_source,
    },
    layout::SceneLayout,
    loading::{Priority, Stage, Usage},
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
    let audio = AudioBindings::from_layout(layout).map_err(|error| format!("{error:?}"))?;
    let bgm = match audio.select_bgm(BgmSelection::Automatic) {
        Ok(AudioSelection::Play(track)) => Some(track.reference),
        Ok(AudioSelection::Keep | AudioSelection::Silence) => None,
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
    let mut resources: BTreeMap<&str, BTreeSet<Usage<'_>>> = BTreeMap::new();
    for stage in [Stage::Entry, Stage::Visible] {
        let plan = document
            .load_plan(layout, &ticket, stage, &visible.nodes, &empty, bgm)
            .map_err(|error| format!("{error:?}"))?;
        for (&path, resource) in plan.resources() {
            resources.entry(path).or_default().extend(
                resource
                    .uses
                    .iter()
                    .copied()
                    .filter(|usage| usage.priority != Priority::OnDemand),
            );
        }
    }
    let checks: Vec<_> = resources
        .into_iter()
        .filter_map(|(path, uses)| {
            let priority = uses.iter().map(|usage| usage.priority).max()?;
            let references: BTreeSet<_> = uses.iter().map(|usage| usage.reference).collect();
            Some(json!({"path": path, "required": priority == Priority::Required, "references": references}))
        })
        .collect();
    Ok(json!({"resources": checks, "transition_issue": transition_issue}))
}
