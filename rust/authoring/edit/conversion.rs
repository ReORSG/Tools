use scene_logic::{
    asset::PathUse,
    document::{ImageState, SceneDocument, WindowBinding},
    edit::{AssetRef, Kind},
    transition::SceneName,
    uv::TextureSize,
    window::OutputLimits,
};
use std::collections::BTreeMap;

pub fn convert_root(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = request["source"]
        .as_str()
        .and_then(AssetRef::parse)
        .ok_or("Invalid conversion source")?;
    let destination = match request["destination"].as_str() {
        Some("image") => Kind::Image,
        Some("button") => Kind::Button,
        Some("toggle button") => Kind::Toggle,
        Some("window") => Kind::Window,
        _ => return Err("Invalid conversion destination".into()),
    };
    let state = match request["state"].as_str() {
        Some("idle" | "off") => Some(ImageState::Idle),
        Some("on push" | "on") => Some(ImageState::Pressed),
        None if request["state"].is_null() => None,
        _ => return Err("Invalid conversion state".into()),
    };
    let choices = request["initial_choices"]
        .as_object()
        .ok_or("Invalid initial toggle choices")?
        .iter()
        .map(|(group, name)| {
            Ok((
                group.clone(),
                name.as_str()
                    .ok_or("Invalid initial toggle name")?
                    .to_owned(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let raw = &request["document"];
    let scene_name = raw["scene"]
        .as_str()
        .and_then(SceneName::new)
        .ok_or("Invalid Scene name")?;
    // Conversion consumes the editor's resolved view, as does window texture sizing.
    let scene = SceneDocument::from_resolved_value(raw.clone(), Some(scene_name.as_str()))?;
    let next = if destination == Kind::Window {
        let integer = |value: Option<u64>| {
            value
                .and_then(|value| u32::try_from(value).ok())
                .ok_or("Invalid window conversion dimensions")
        };
        let texture = TextureSize::new(
            integer(request["texture"][0].as_u64())?,
            integer(request["texture"][1].as_u64())?,
        )
        .ok_or("Invalid texture size")?;
        let limits = OutputLimits::UNBOUNDED;
        let binding = WindowBinding::parse(&request["window"], PathUse::Authoring, limits)
            .map_err(|error| format!("{error:?}"))?;
        binding
            .geometry(texture, limits)
            .map_err(|error| format!("{error:?}"))?;
        scene.convert_image_to_window(&source, texture, binding.window, limits)
    } else {
        scene.convert_visual_asset(&source, destination, state, &choices)
    }
    .map_err(|error| format!("{error:?}"))?;
    let mut plan = raw.clone();
    plan["assets"]["ui"]["image"] = next.assets.ui.image.into_iter().collect();
    plan["assets"]["ui"]["button"] = next.assets.ui.button.into_iter().collect();
    plan["assets"]["ui"]["toggle button"] = next.assets.ui.toggle.into_iter().collect();
    plan["assets"]["ui"]["window"] = next.assets.ui.window.into_iter().collect();
    plan["asset_order"] = next.asset_order.into();
    plan["critical"] = next.critical.into();
    plan["prefetch"] = next.prefetch.into();
    plan["scroll_groups"] = next.scroll_groups.into_iter().collect();
    Ok(plan.to_string())
}
