use scene_logic::audio::{Audio, BgmIntent, BgmSelection, BgmTarget, Track, Volume, select_bgm};

pub fn select_registration(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let entries = request["names"]
        .as_array()
        .ok_or("Invalid BGM registration names")?
        .iter()
        .map(|value| value.as_str().ok_or("Invalid BGM registration name"))
        .collect::<Result<Vec<_>, _>>()?;
    let names = entries.iter().copied().collect();
    let selection = if request["name"].is_null() {
        BgmSelection::Automatic
    } else {
        BgmSelection::Named(request["name"].as_str().ok_or("Invalid BGM selection")?)
    };
    match select_bgm(&names, selection).map_err(|error| format!("{error:?}"))? {
        BgmTarget::Play(name) => entries
            .iter()
            .position(|entry| *entry == name)
            .map(|index| index.to_string())
            .ok_or_else(|| "Unknown BGM registration".into()),
        BgmTarget::Keep | BgmTarget::Silence => Ok("null".into()),
    }
}

pub fn retain_bgm(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let digest = |key: &str| {
        request[key]
            .as_str()
            .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or("Invalid BGM content hash")
    };
    let mut audio = Audio::default();
    keep(&mut audio, digest("playing")?)?;
    Ok(keep(&mut audio, digest("candidate")?)?.to_string())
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
