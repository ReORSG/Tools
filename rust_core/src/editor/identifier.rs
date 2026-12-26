use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Field {
    CharacterPreview,
    Quest,
    Enemy,
    DropItem,
}

impl Field {
    pub(crate) fn accepts(self, text: &str) -> bool {
        match self {
            // The preview service owns the range check. Its caller only checks spelling.
            Self::CharacterPreview => {
                text == "0"
                    || (!text.is_empty()
                        && !text.starts_with('0')
                        && text.bytes().all(|b| b.is_ascii_digit()))
            }
            Self::Quest | Self::Enemy => crate::canonical(text, 0, u32::MAX.into()).is_ok(),
            Self::DropItem => crate::canonical(text, 1, u32::MAX.into()).is_ok(),
        }
    }
}
