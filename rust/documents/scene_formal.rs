use scene_logic::document::{
    SceneDocument, attached_text, button_transitions, resolve_attached_effect,
};

pub fn validate(scene: &SceneDocument) -> Result<(), String> {
    let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
    for (reference, node) in &layout.nodes {
        if reference.parts().0 == scene_logic::edit::Kind::Image {
            scene_logic::document::Shape::from_image(node.data)
                .map_err(|error| format!("{}: {error:?}", reference.as_str()))?;
        }
    }
    let labels = attached_text(&layout)
        .map_err(|error| format!("Invalid Scene attached text: {error:?}"))?;
    for (reference, labels) in labels {
        if labels
            .iter()
            .any(|label| label.text().chars().any(|c| c.is_control() && c != '\n'))
        {
            return Err(format!(
                "{}: テキストに使用できない制御文字があります。",
                reference.as_str()
            ));
        }
    }
    button_transitions(&layout)
        .map_err(|(reference, error)| format!("{}: {error:?}", reference.as_str()))?;
    if let Some(button) = scene
        .assets
        .background
        .get("main")
        .and_then(|background| background.get("button"))
    {
        resolve_attached_effect(button, |name| scene.assets.se.get(name))
            .map_err(|error| format!("background.main: {error:?}"))?;
    }
    Ok(())
}
