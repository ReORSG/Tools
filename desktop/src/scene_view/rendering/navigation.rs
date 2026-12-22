use scene_logic::transition::SceneName;
use std::path::Path;
use tools_desktop::{Document, Editor, parse_resolved_scene, scene};

pub(in crate::scene_view) fn load(root: &Path, name: SceneName<'_>) -> Result<Document, String> {
    let file = tools_desktop::scene_catalog::resolve(root, name.as_str())?;
    let document = Document::open(root, Editor::Scene, &file)?;
    let scene = parse_resolved_scene(document.text.as_bytes(), Some(name.as_str()))?;
    scene
        .prepare_editor(scene::LIMITS)
        .map_err(|error| format!("{error:?}"))?;
    Ok(document)
}
