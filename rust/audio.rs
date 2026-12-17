use super::audio_policy::{bgm_content_id, selection_index};
use scene_logic::asset::{AssetPath, PathUse};
use scene_logic::audio::{Audio, BgmIntent, Track, Volume};
use scene_logic::document::{SceneDocument, resolve_attached_effect};
use scene_logic::edit::{AssetRef, Kind};
use scene_logic::layout::LoadingFlags;
use serde_json::Value;
use std::collections::BTreeSet;

pub fn edit_registration(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let raw = &request["document"];
    let mut scene = SceneDocument::from_value(raw.clone(), None)?;
    let kind = match request["kind"].as_str() {
        Some("bgm") => Kind::Bgm,
        Some("se") => Kind::Se,
        _ => return Err("Invalid audio kind".into()),
    };
    let name = request["name"].as_str().ok_or("Invalid audio name")?;
    let reference = AssetRef::new(kind, name).ok_or("Invalid audio name")?;
    let flags = LoadingFlags {
        critical: request["critical"]
            .as_bool()
            .ok_or("Invalid critical flag")?,
        prefetch: request["prefetch"]
            .as_bool()
            .ok_or("Invalid prefetch flag")?,
    };
    let replacement = if request["file"].is_null() {
        None
    } else {
        let file = request["file"].as_str().ok_or("Invalid audio file")?;
        let path =
            AssetPath::new(file, PathUse::Authoring).map_err(|error| format!("{error:?}"))?;
        if !path.is_one_of(&["wav", "mp3", "ogg", "hca"]) {
            return Err("Invalid authoring audio format".into());
        }
        Some(serde_json::json!({"file": file}))
    };
    if request["previous"].is_null() {
        scene = scene
            .insert_root(&reference, replacement.ok_or("Missing audio file")?, flags)
            .map_err(|error| format!("{error:?}"))?;
    } else {
        let previous = request["previous"]
            .as_str()
            .ok_or("Invalid previous audio name")?;
        let source = AssetRef::new(kind, previous).ok_or("Invalid previous audio name")?;
        scene = scene
            .rename_asset(&source, name)
            .map_err(|error| format!("{error:?}"))?;
        if let Some(record) = replacement {
            let registry = match kind {
                Kind::Bgm => &mut scene.assets.bgm,
                Kind::Se => &mut scene.assets.se,
                _ => unreachable!("validated audio kind"),
            };
            registry.insert(name.to_owned(), record);
        }
        for (refs, enabled) in [
            (&mut scene.critical, flags.critical),
            (&mut scene.prefetch, flags.prefetch),
        ] {
            if enabled && !refs.iter().any(|item| item == reference.as_str()) {
                refs.push(reference.as_str().to_owned());
            } else if !enabled {
                refs.retain(|item| item != reference.as_str());
            }
        }
        scene.layout().map_err(|error| format!("{error:?}"))?;
    }
    super::edit::asset_edit_response(raw, Ok(scene))
}

pub fn effect_reference_issues(input: &str) -> Result<String, String> {
    let (names, entries): (BTreeSet<String>, Vec<(String, Value)>) =
        scene_logic::json::parse(input)?;
    let issues: Vec<_> = entries
        .iter()
        .filter_map(|(reference, entry)| {
            resolve_attached_effect(entry, |name| names.get(name))
                .err()
                .map(|_| reference)
        })
        .collect();
    serde_json::to_string(&issues).map_err(|error| error.to_string())
}

pub fn select_registration(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let entries = request["names"]
        .as_array()
        .ok_or("Invalid BGM registration names")?
        .iter()
        .map(|value| value.as_str().ok_or("Invalid BGM registration name"))
        .collect::<Result<Vec<_>, _>>()?;
    let requested = if request["name"].is_null() {
        None
    } else {
        Some(request["name"].as_str().ok_or("Invalid BGM selection")?)
    };
    let selected = selection_index(&entries, requested).map_err(|error| format!("{error:?}"))?;
    serde_json::to_string(&selected).map_err(|error| error.to_string())
}

pub fn retain_bgm(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let digest = |key: &str| {
        request[key]
            .as_str()
            .and_then(bgm_content_id)
            .ok_or("Invalid BGM content hash")
    };
    let mut audio = Audio::default();
    let playing = digest("playing")?;
    let candidate = digest("candidate")?;
    keep(&mut audio, &playing)?;
    Ok(keep(&mut audio, &candidate)?.to_string())
}

fn keep<'a>(audio: &mut Audio<'a>, content_id: &'a str) -> Result<bool, String> {
    let track = Track {
        content_id,
        looped: true,
        volume: Volume::percent(100).expect("valid volume"),
    };
    let token = audio
        .prepare_bgm(track)
        .map_err(|error| format!("{error:?}"))?;
    let intent = audio
        .finish_bgm(token, true)
        .map_err(|error| format!("{error:?}"))?;
    Ok(matches!(intent, BgmIntent::Keep))
}
