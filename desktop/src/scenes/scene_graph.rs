use crate::scene_catalog;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};
use tools_platform::{path, read, write};

const GRAPH_PATH: &str = "out/.development_tool_suite/scene_transition_graph.json";

// Only authored Scene references are visited. Asset names, arbitrary strings
// and controller data are separate namespaces.
fn visit_transition(value: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    match value["mode"].as_str() {
        Some("normal") => {
            if let Some(scene) = value.get_mut("scene") {
                visit(scene);
            }
        }
        Some("conditional") => {
            if let Some(routes) = value.get_mut("routes").and_then(Value::as_array_mut) {
                for route in routes {
                    if let Some(scene) = route.get_mut("scene") {
                        visit(scene);
                    }
                }
            }
        }
        _ => {}
    }
}

fn visit_asset(value: &mut Value, button: bool, visit: &mut impl FnMut(&mut Value)) {
    if button {
        if let Some(transition) = value.get_mut("transition") {
            visit_transition(transition, visit);
        }
        if let Some(events) = value.get_mut("events").and_then(Value::as_array_mut) {
            for event in events {
                if event["type"] == "open_overlay"
                    && let Some(scene) = event.get_mut("scene")
                {
                    visit(scene);
                }
            }
        }
        return;
    }
    if let Some(states) = value.get_mut("states").and_then(Value::as_array_mut) {
        for state in states {
            visit_asset(state, false, visit);
        }
    }
    if let Some(events) = value.get_mut("events").and_then(Value::as_array_mut) {
        for event in events {
            if event["type"] != "show" {
                continue;
            }
            let Some(asset) = event.get_mut("asset") else {
                continue;
            };
            let button = asset["group"] == "button";
            if (button
                || matches!(
                    asset["group"].as_str(),
                    Some("toggle button" | "cycle button")
                ))
                && let Some(child) = asset.get_mut("data")
            {
                visit_asset(child, button, visit);
            }
        }
    }
}

fn visit_references(document: &mut Value, mut visit: impl FnMut(&mut Value)) {
    if let Some(overlays) = document.get_mut("overlays").and_then(Value::as_array_mut) {
        for overlay in overlays {
            visit(overlay);
        }
    }
    if let Some(transition) = document.pointer_mut("/assets/background/main/button/transition") {
        visit_transition(transition, &mut visit);
    }
    if let Some(ui) = document.pointer_mut("/assets/ui") {
        for (group, button) in [
            ("button", true),
            ("toggle button", false),
            ("cycle button", false),
        ] {
            if let Some(assets) = ui.get_mut(group).and_then(Value::as_object_mut) {
                for asset in assets.values_mut() {
                    visit_asset(asset, button, &mut visit);
                }
            }
        }
    }
}

fn rewrite(document: &mut Value, old: &str, new: &str) {
    visit_references(document, |target| {
        if target.as_str() == Some(old) {
            *target = json!(new);
        }
    });
}

pub(crate) fn rewrite_own_references(text: &str, file: &str) -> Result<String, String> {
    let mut document = tools_core::json::parse(text.as_bytes(), read::MAX_READ)?;
    let name = document["scene"]
        .as_str()
        .ok_or("Scene名がありません。")?
        .to_owned();
    if let Some(old) = scene_catalog::name(file)
        && old != name
    {
        rewrite(&mut document, old, &name);
    }
    serde_json::to_string(&document).map_err(|error| error.to_string())
}

fn node(file: &str, bytes: &[u8]) -> Result<Value, String> {
    let name = scene_catalog::name(file).ok_or("Sceneパスが不正です。")?;
    let mut document = tools_core::json::parse(bytes, read::MAX_READ)?;
    if document["version"] != scene_logic::migration::CURRENT_SCENE_VERSION
        || document["scene"] != name
    {
        return Err(format!("{file}: Scene名またはバージョンが不一致です。"));
    }
    scene_logic::document::validate_scene_asset_references(&document)?;
    let mut destinations = BTreeSet::new();
    visit_references(&mut document, |target| {
        if let Some(name) = target.as_str() {
            destinations.insert(name.to_owned());
        }
    });
    let edges = serde_json::to_vec(&destinations).map_err(|error| error.to_string())?;
    Ok(
        json!({"path":file,"sha256":read::digest(bytes),"destinations":destinations,
        "destinations_sha256":read::digest(&edges)}),
    )
}

fn build(root: &Path) -> Result<Value, String> {
    let cached = read_graph(root)?;
    let mut graph = json!({"version":1,"nodes":{},"errors":{}});
    for (name, file) in scene_catalog::catalogue(root, None)? {
        let result = read::read_at(root, &file, read::MAX_READ)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                let entry = cached.as_ref().and_then(|graph| graph["nodes"].get(&name));
                if let Some(entry) = entry
                    && entry["path"] == file
                    && entry["sha256"] == read::digest(&bytes)
                    && entry["destinations"].as_array().is_some_and(|names| {
                        names.iter().all(Value::is_string)
                            && serde_json::to_vec(names).is_ok_and(|edges| {
                                entry["destinations_sha256"] == read::digest(&edges)
                            })
                    })
                {
                    return Ok(entry.clone());
                }
                node(&file, &bytes)
            });
        match result {
            Ok(entry) => graph["nodes"][name] = entry,
            Err(error) => graph["errors"][file] = json!(error),
        }
    }
    Ok(graph)
}

fn read_graph(root: &Path) -> Result<Option<Value>, String> {
    let file = path::resolve(root, GRAPH_PATH, false).map_err(|error| error.to_string())?;
    if !file.is_file() {
        return Ok(None);
    }
    let bytes =
        read::read_at(root, GRAPH_PATH, read::MAX_READ).map_err(|error| error.to_string())?;
    Ok(tools_core::json::parse(&bytes, read::MAX_READ)
        .ok()
        .filter(|graph| {
            graph["version"] == 1 && graph["nodes"].is_object() && graph["errors"].is_object()
        }))
}

fn persist(root: &Path, graph: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(graph).map_err(|error| error.to_string())?;
    write::atomic_write(root, GRAPH_PATH, &bytes, write::WritePolicy::Recovery)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn initialize(root: &Path) -> Result<(), String> {
    let _lock = write::lock_scene_catalogue(root).map_err(|error| error.to_string())?;
    write::recover_scene_rename(root).map_err(|error| error.to_string())?;
    let graph = build(root)?;
    persist(root, &graph)?;
    require_complete(&graph)
}

fn require_complete(graph: &Value) -> Result<(), String> {
    if let Some((file, error)) = graph["errors"]
        .as_object()
        .and_then(|errors| errors.iter().next())
    {
        return Err(format!("参照グラフを確定できません: {file}: {error}"));
    }
    Ok(())
}

pub(crate) fn rename_references(
    root: &Path,
    source: &str,
    target: &str,
) -> Result<Vec<write::SceneRewrite>, String> {
    let old = scene_catalog::name(source).ok_or("元のScene名が不正です。")?;
    let new = scene_catalog::name(target).ok_or("変更後のScene名が不正です。")?;
    if old == new {
        return Ok(Vec::new());
    }
    // Reconcile external edits before relying on the persisted directed graph.
    let graph = build(root)?;
    persist(root, &graph)?;
    require_complete(&graph)?;
    let mut rewrites = Vec::new();
    for entry in graph["nodes"].as_object().unwrap().values() {
        let file = entry["path"].as_str().unwrap();
        if file == source
            || !entry["destinations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|name| name == old)
        {
            continue;
        }
        let bytes = read::read_at(root, file, read::MAX_READ)
            .map_err(|error| format!("{file}: {error}"))?;
        let hash = read::digest(&bytes);
        if entry["sha256"] != hash {
            return Err(format!("{file}: 参照元が外部で変更されました。"));
        }
        let mut document = tools_core::json::parse(&bytes, read::MAX_READ)?;
        rewrite(&mut document, old, new);
        rewrites.push(write::SceneRewrite {
            path: file.to_owned(),
            expected: hash,
            content: serde_json::to_vec(&document).map_err(|error| error.to_string())?,
        });
    }
    Ok(rewrites)
}

pub(crate) fn after_save(
    root: &Path,
    file: &str,
    content: &[u8],
    relocated: bool,
) -> Result<(), String> {
    if relocated {
        return persist(root, &build(root)?);
    }
    let mut graph = match read_graph(root)? {
        Some(graph) => graph,
        None => build(root)?,
    };
    let name = scene_catalog::name(file).ok_or("Scene名が不正です。")?;
    graph["nodes"][name] = node(file, content)?;
    graph["errors"].as_object_mut().unwrap().shift_remove(file);
    persist(root, &graph)
}
