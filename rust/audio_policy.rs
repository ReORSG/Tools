use scene_logic::audio::{AudioError, BgmSelection, BgmTarget, select_bgm};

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
