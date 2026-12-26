use scene_logic::{
    asset::{AssetPath, ImageSource, PathError, PathUse, TextureStorage},
    document::{
        LoadDiagnostics, SceneDocument, VisualError, VisualSources, button_appearance,
        button_transitions, image_source, visual_sources,
    },
    edit::{AssetRef, Kind},
    layout::SceneLayout,
    loading::{Dependency, Priority, Readiness, Role, Stage},
    migration::CURRENT_SCENE_VERSION,
    transition::{Controller, Identity, SceneName, Ticket},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn scene_asset_path(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let authored = request["path"].as_str().ok_or("Missing Scene asset path")?;
    let relative = authored.strip_prefix("./").unwrap_or(authored);
    let logical = format!("./{relative}");
    let usage = if request["runtime"].as_bool().unwrap_or_default() {
        PathUse::Runtime
    } else {
        PathUse::Authoring
    };
    let path = AssetPath::new(&logical, usage).map_err(|error| format!("{error:?}"))?;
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
    let (_, plan) = prepare_plan(document, layout)?;
    let transition_issue = button_transitions(layout)
        .err()
        .map(|(reference, error)| json!({"reference": reference.as_str(), "reason": format!("{error:?}")}));
    let mut images_by_reference = BTreeMap::new();
    let checks: Vec<_> = plan
        .scheduled_resources()
        .into_iter()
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
                let images = images_by_reference
                    .entry(reference)
                    .or_insert_with(|| binding_images(asset.parts().0, layout.nodes[&asset].data));
                for &source in images.iter() {
                    if let ImageSource::PlistSprite {
                        path: plist,
                        sprite,
                        texture,
                    } = source
                        && plist.relative() == path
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

fn prepare_plan<'a>(
    document: &'a SceneDocument,
    layout: &'a SceneLayout<'a, Value>,
) -> Result<(Ticket, LoadDiagnostics<'a>), String> {
    let name = SceneName::new(&document.scene)
        .filter(|_| document.version == CURRENT_SCENE_VERSION)
        .ok_or("Invalid runtime Scene name")?;
    let graph = document
        .visibility_graph(layout)
        .map_err(|error| format!("{error:?}"))?;
    let empty = BTreeSet::new();
    let visible = graph.visibility(&graph.initial_on(), &BTreeMap::new());
    let bgm_references: Vec<_> = layout
        .nodes
        .keys()
        .filter(|reference| reference.parts().0 == Kind::Bgm)
        .map(AssetRef::as_str)
        .collect();
    let bgm = crate::presentation::audio_policy::selection_index(&bgm_references, None)
        .map_err(|error| format!("{error:?}"))?
        .map(|index| bgm_references[index]);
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
    Ok((ticket, plan))
}

pub fn inspection_results(input: &str, limit: usize) -> Result<String, String> {
    let request = scene_logic::json::parse_value_with_limit(input, limit)?;
    // The host reports inspections against the same resolved paths used by diagnostics.
    let document = SceneDocument::from_resolved_value(request["document"].clone(), None)?;
    let layout = document.layout().map_err(|error| format!("{error:?}"))?;
    let (ticket, mut plan) = prepare_plan(&document, &layout)?;
    let inspected = request["files"]
        .as_object()
        .ok_or("Invalid Scene file findings")?;
    let mut unchecked = BTreeSet::new();
    while let Some((path, _)) = plan.next_check() {
        let ready = if let Some(finding) = inspected.get(path) {
            let dependencies = finding["dependencies"]
                .as_array()
                .ok_or("Invalid discovered Scene dependencies")?
                .iter()
                .map(inspected_dependency)
                .collect::<Result<Vec<_>, _>>()?;
            let ready = finding["ready"]
                .as_bool()
                .ok_or("Invalid Scene file readiness")?;
            if ready || !dependencies.is_empty() {
                plan.complete_check(&ticket, path, Ok(&dependencies))
                    .map_err(|error| format!("{error:?}"))?;
            }
            ready
        } else {
            unchecked.insert(path);
            false
        };
        if !ready {
            plan.complete_check(&ticket, path, Err(()))
                .map_err(|error| format!("{error:?}"))?;
        }
    }
    let mut critical_ready = plan.issues.is_empty() && button_transitions(&layout).is_ok();
    let resources: Vec<_> = plan
        .scheduled_resources()
        .into_iter()
        .map(|(path, resource)| {
            let required = resource.priority() == Priority::Required;
            critical_ready &= !required || resource.readiness == Readiness::Ready;
            let failed_bindings: BTreeSet<_> = inspected
                .get(path)
                .and_then(|finding| finding["failed_bindings"].as_array())
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            critical_ready &= !resource.uses.iter().any(|usage| {
                usage.priority == Priority::Required && failed_bindings.contains(usage.reference)
            });
            let readiness = match resource.readiness {
                Readiness::Ready => "ready",
                _ if unchecked.contains(path) => "pending",
                _ => "failed",
            };
            let mut check = json!({"path": path, "required": required, "readiness": readiness});
            if !failed_bindings.is_empty() {
                check["failed_bindings"] = json!(failed_bindings);
            }
            check
        })
        .collect();
    Ok(json!({"critical_ready": critical_ready, "resources": resources}).to_string())
}

fn inspected_dependency(value: &Value) -> Result<Dependency<'_>, &'static str> {
    let path = value.as_str().ok_or("Invalid discovered Scene path")?;
    let logical = format!("./assets/{path}");
    let asset =
        AssetPath::new(&logical, PathUse::Runtime).map_err(|_| "Invalid discovered Scene path")?;
    let role = if asset.is_one_of(&["plist"]) {
        Role::Plist
    } else if asset.is_one_of(&["png", "jpg"]) {
        Role::Texture
    } else {
        return Err("Invalid discovered Scene dependency format");
    };
    Ok(Dependency { path, role })
}

fn binding_images(kind: Kind, data: &Value) -> Vec<ImageSource<'_>> {
    let usage = PathUse::Runtime;
    if kind == Kind::Button {
        let Ok(button) = button_appearance(data, usage) else {
            return Vec::new();
        };
        return [button.idle, button.pressed]
            .into_iter()
            .flat_map(|state| state.image_parts().into_iter().flatten())
            .collect();
    }
    match visual_sources(kind, data, usage) {
        Ok(Some(VisualSources::Image(image))) => vec![image],
        Ok(Some(VisualSources::Toggle { off, on })) => vec![off, on],
        _ => Vec::new(),
    }
}
