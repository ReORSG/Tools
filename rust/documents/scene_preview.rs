use scene_logic::document::{SceneDocument, attached_text, button_transitions};
use serde_json::json;

pub fn validate_output_fields(input: &str, limit: usize) -> Result<String, String> {
    let document = scene_logic::json::parse_value_with_limit(input, limit)?;
    super::scene_formal::validate(&SceneDocument::from_value(document, None)?)?;
    Ok("null".into())
}

pub fn preview_document(input: &str, limit: usize) -> Result<String, String> {
    let document = scene_logic::json::parse_value_with_limit(input, limit)?;
    // The host has already validated wire identities and resolved local paths.
    let scene = SceneDocument::from_resolved_value(document.clone(), None)?;
    let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
    button_transitions(&layout)
        .map_err(|(reference, error)| format!("{}: {error:?}", reference.as_str()))?;
    attached_text(&layout).map_err(|error| format!("Invalid Scene attached text: {error:?}"))?;
    scene
        .scroll_group_bindings()
        .map_err(|error| format!("Invalid Scene scroll group: {error:?}"))?;
    let layers: Vec<_> = layout
        .draw_order()
        .map(|reference| reference.as_str())
        .collect();
    let diagnostics = super::load_plan::diagnostics_for_layout(&scene, &layout);
    Ok(json!({"data": document, "layers": layers, "diagnostics": diagnostics}).to_string())
}

pub fn generated_document_references(input: &str, limit: usize) -> Result<String, String> {
    let document = scene_logic::json::parse_value_with_limit(input, limit)?;
    let references: Vec<_> = scene_logic::migration::generated_references(&document).collect();
    serde_json::to_string(&references).map_err(|error| error.to_string())
}
