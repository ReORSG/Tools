use scene_logic::text::{FontRef, Label, TextError};
use serde_json::Value;

pub fn validation_code(value: &Value) -> u32 {
    if !value.is_object() {
        return 1;
    }
    match label(value) {
        Ok(_) => 0,
        Err(TextError::Text) => 2,
        Err(TextError::Offset) => 3,
        Err(TextError::FontSize) => 4,
        Err(TextError::FontPath) => 5,
        Err(TextError::Color) => 6,
        Err(TextError::Bounds) => 1,
    }
}

fn label(value: &Value) -> Result<Label<'_>, TextError> {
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
