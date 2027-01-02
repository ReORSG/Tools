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
    for (reference, node) in &layout.nodes {
        use scene_logic::edit::Kind;
        let (kind, _) = reference.parts();
        if matches!(kind, Kind::Bgm | Kind::Se) {
            let file = &node.data["file"];
            let name = file
                .as_str()
                .or_else(|| file["name"].as_str())
                .unwrap_or_default();
            if node.data.as_object().is_none_or(|fields| fields.len() != 1)
                || !name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("hca"))
            {
                return Err(format!(
                    "{}: 公開Sceneの音声はHCAのみです。",
                    reference.as_str()
                ));
            }
        }
        let background = (kind == Kind::Background)
            .then(|| node.data.get("button"))
            .flatten();
        for owner in std::iter::once(node.data).chain(background) {
            resolve_attached_effect(owner, |name| scene.assets.se.get(name))
                .map_err(|error| format!("{}: {error:?}", reference.as_str()))?;
        }
    }
    Ok(())
}
