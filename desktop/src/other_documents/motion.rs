use std::{collections::BTreeMap, path::Path};
use tools_core::motion_edit;
use tools_platform::{path, read};
pub fn motion_encode(root: &Path, text: &str) -> Result<String, String> {
    let project = tools_core::json::parse(text.as_bytes(), tools_platform::write::MAX_WRITE)?;
    let mut observed = BTreeMap::new();
    if let Some(assets) = project["assets"].as_object() {
        for asset in assets.values() {
            for entry in
                std::iter::once(asset).chain(asset["dependencies"].as_array().into_iter().flatten())
            {
                if let Some(file) = entry["local_path"].as_str()
                    && let Ok(relative) = motion_relative(root, file)
                {
                    observed.insert(
                        file.to_owned(),
                        read::hash_at(root, &relative).map_err(|e| e.to_string())?,
                    );
                }
            }
        }
    }
    let issues = motion_edit::validate_project(&project, &observed, false);
    if let Some(issue) = issues.iter().find(|issue| issue.level == "error") {
        return Err(format!("{}: {}", issue.source_path, issue.message_ja));
    }
    serde_json::to_string_pretty(&project).map_err(|e| e.to_string())
}

pub fn motion_relative(root: &Path, file: &str) -> Result<String, String> {
    let file_path = Path::new(file);
    let relative = if file_path.is_absolute() {
        path::relative(root, file_path)
            .or_else(|_| path::relative(&root.canonicalize()?, file_path))
            .map_err(|e| e.to_string())?
    } else {
        file.trim_start_matches("./").replace('\\', "/")
    };
    if !relative.starts_with("assets/") {
        return Err("Motion asset must be inside the workspace assets directory".into());
    }
    path::resolve(root, &relative, true).map_err(|e| e.to_string())?;
    Ok(relative)
}

pub fn import_asset(root: &Path, file: &str) -> Result<serde_json::Value, String> {
    use scene_logic::{
        asset::{AssetPath, PathUse},
        export::{Catalog, Kind},
    };
    use serde_json::json;
    let relative = motion_relative(root, file)?;
    let wire = format!("./{relative}");
    let source = AssetPath::new(&wire, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
    let raw = read::read_at(root, &relative, 24 * 1024 * 1024).map_err(|e| e.to_string())?;
    let doc = crate::parse_export(&raw, 24 * 1024 * 1024)?;
    if doc.kind() != Kind::Armature {
        return Err("Select an Armature ExportJson".into());
    }
    let mut armatures = serde_json::Map::new();
    for animation in doc.raw()["animation_data"]
        .as_array()
        .ok_or("Missing animations")?
    {
        let owner = animation["name"].as_str().ok_or("Missing armature name")?;
        let mut motions = serde_json::Map::new();
        for motion in animation["mov_data"]
            .as_array()
            .ok_or("Missing movements")?
        {
            let name = motion["name"].as_str().ok_or("Missing movement name")?;
            let movement = doc
                .armature_movement(Some(owner), name)
                .map_err(|e| format!("{e:?}"))?;
            motions.insert(
                name.into(),
                json!({"duration":movement.duration as u64,"loop":movement.looping}),
            );
        }
        armatures.insert(owner.into(), serde_json::Value::Object(motions));
    }
    let assets = path::resolve(root, "assets", false).map_err(|e| e.to_string())?;
    let names: Vec<_> = read::list(
        &assets,
        &[".plist".into(), ".png".into(), ".jpg".into()],
        250_000,
        64,
    )
    .map_err(|e| e.to_string())?
    .iter()
    .filter_map(|entry| entry["path"].as_str())
    .map(|file| format!("./assets/{file}"))
    .collect();
    let catalog = Catalog::new(
        source,
        names
            .iter()
            .filter_map(|name| AssetPath::new(name, PathUse::Authoring).ok()),
    )
    .map_err(|e| format!("{e:?}"))?;
    let dependencies = doc
        .dependencies(source, &catalog)
        .map_err(|e| format!("{e:?}"))?;
    let mut resolved = std::collections::BTreeSet::new();
    let mut unresolved = Vec::new();
    for dependency in dependencies
        .atlases
        .into_iter()
        .chain(dependencies.images)
        .chain(dependencies.particles)
    {
        if let Some(source) = dependency.path {
            resolved.insert(source.relative().to_owned());
        } else if !dependency.inferred {
            unresolved.push(dependency.reference);
        }
    }
    let mut kinds = BTreeMap::new();
    for dependency in resolved.clone() {
        let wire = format!("./assets/{dependency}");
        let source = AssetPath::new(&wire, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
        if !source.is_one_of(&["plist"]) {
            continue;
        }
        let file = format!("assets/{dependency}");
        let bytes = read::read_at(root, &file, read::MAX_READ).map_err(|e| e.to_string())?;
        let parsed = crate::plist::parse(&bytes)?;
        let external = if scene_logic::atlas::plist_frame_geometry(&parsed).is_ok() {
            kinds.insert(dependency.clone(), "plist_atlas");
            match scene_logic::atlas::plist_texture(&parsed, source, None, None, None)
                .map_err(|e| format!("{e:?}"))?
            {
                scene_logic::atlas::AtlasTexture::Embedded(_) => None,
                scene_logic::atlas::AtlasTexture::External(paths) => Some(
                    paths
                        .select(|candidate| {
                            AssetPath::new(candidate, PathUse::Authoring)
                                .ok()
                                .and_then(|path| {
                                    let physical = format!("assets/{}", path.relative());
                                    tools_platform::path::resolve(root, &physical, true)
                                        .ok()
                                        .map(|_| path.relative().to_owned())
                                })
                        })
                        .map_err(|e| format!("{e:?}"))?,
                ),
            }
        } else {
            kinds.insert(dependency.clone(), "plist_particle");
            match scene_logic::atlas::particle_texture_source(
                &parsed,
                source,
                None,
                PathUse::Authoring,
            )
            .map_err(|e| format!("{e:?}"))?
            {
                scene_logic::atlas::ParticleTexture::Embedded(_) => None,
                scene_logic::atlas::ParticleTexture::External(path) => Some(
                    AssetPath::new(&path, PathUse::Authoring)
                        .map_err(|e| format!("{e:?}"))?
                        .relative()
                        .to_owned(),
                ),
            }
        };
        if let Some(external) = external {
            resolved.insert(external);
        }
    }
    let mut records = Vec::new();
    for dependency in resolved {
        let file = format!("assets/{dependency}");
        let digest = read::hash_at(root, &file).map_err(|e| e.to_string())?;
        records.push(json!({"relative_path":dependency,"local_path":root.join(file),"sha256":digest,"type":kinds.get(&dependency).copied().unwrap_or("image")}));
    }
    let bones = doc.raw()["armature_data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|armature| armature["bone_data"].as_array().map_or(0, Vec::len))
        .sum::<usize>();
    Ok(
        json!({"type":"exportjson_1x","relative_path":source.relative(),"local_path":root.join(&relative),"asset_root":assets,"sha256":read::digest(&raw),"armatures":armatures,"dependencies":records,"unresolved_references":unresolved,"bone_count":bones}),
    )
}
