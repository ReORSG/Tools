use scene_logic::text::{FontRef, Label, TextError};
use serde_json::Value;

const FIELDS: [&str; 6] = ["text", "offset_x", "offset_y", "font", "font_size", "color"];

pub fn raster_key_fields(label: Label<'_>) -> (&str, &str, u16, [u8; 4]) {
    let key = label.raster_key();
    (key.text, key.font.path(), key.font_size, key.rgba)
}

pub fn has_label_fields(value: &Value) -> bool {
    value.as_object().is_some_and(|fields| {
        fields.len() == FIELDS.len() && FIELDS.iter().all(|field| fields.contains_key(*field))
    })
}

#[cfg(target_arch = "wasm32")]
pub fn validation_code(value: &Value) -> u32 {
    if !has_label_fields(value) {
        return 1;
    }
    match label(value) {
        Ok(_) => 0,
        Err(error) => error_code(error),
    }
}

pub fn error_code(error: TextError) -> u32 {
    match error {
        TextError::Text => 2,
        TextError::Offset => 3,
        TextError::FontSize => 4,
        TextError::FontPath => 5,
        TextError::Color => 6,
        TextError::Bounds => 1,
    }
}

pub fn label(value: &Value) -> Result<Label<'_>, TextError> {
    let font = FontRef::new(value["font"].as_str().ok_or(TextError::FontPath)?)?;
    let offset = |key: &str| value[key].as_f64().ok_or(TextError::Offset);
    let size = value["font_size"]
        .as_u64()
        .and_then(|size| u16::try_from(size).ok())
        .ok_or(TextError::FontSize)?;
    Label::new(
        value["text"].as_str().ok_or(TextError::Text)?,
        [offset("offset_x")?, offset("offset_y")?],
        font,
        size,
        value["color"].as_str().ok_or(TextError::Color)?,
    )
}
