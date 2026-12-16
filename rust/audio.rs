use super::audio_policy::{bgm_content_id, selection_index};
use scene_logic::audio::{Audio, BgmIntent, Track, Volume};
use scene_logic::document::resolve_attached_effect;
use serde_json::Value;
use std::collections::BTreeSet;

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
