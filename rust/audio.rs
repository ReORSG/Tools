use scene_logic::audio::{Audio, BgmIntent, Track, Volume};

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
