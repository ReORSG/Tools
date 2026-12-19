/// tools_core enables serde_json arbitrary_precision in this binary. Parse exact
/// numeric tokens at the host boundary before calling the shared Scene model.
pub fn parse_scene(
    bytes: &[u8],
    name: Option<&str>,
) -> Result<scene_logic::document::SceneDocument, String> {
    let value = tools_core::json::parse(bytes, tools_platform::read::MAX_READ)?;
    scene_logic::document::SceneDocument::from_value(value, name)
}
pub fn parse_export(
    bytes: &[u8],
    limit: usize,
) -> Result<scene_logic::export::ExportDocument, String> {
    let value = tools_core::json::parse(bytes, limit)?;
    scene_logic::export::ExportDocument::from_value(value).map_err(|e| format!("{e:?}"))
}
