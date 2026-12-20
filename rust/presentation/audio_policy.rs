use scene_logic::audio::{AudioError, BgmSelection, BgmTarget, select_bgm};

pub fn bgm_content_id(hash: &str) -> Option<String> {
    (hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
}

pub fn selection_index(
    entries: &[&str],
    requested: Option<&str>,
) -> Result<Option<usize>, AudioError> {
    let names = entries.iter().copied().collect();
    let selection = requested.map_or(BgmSelection::Automatic, BgmSelection::Named);
    match select_bgm(&names, selection)? {
        BgmTarget::Play(name) => entries
            .iter()
            .position(|entry| *entry == name)
            .map(Some)
            .ok_or(AudioError::UnknownRegistration),
        BgmTarget::Keep | BgmTarget::Silence => Ok(None),
    }
}
