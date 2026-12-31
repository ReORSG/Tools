use crate::scene_view::{AssetRef, SceneDocument, Value, commands::groups, egui, scene};
use scene_logic::{
    asset::PathUse,
    document::{ImageState, image_source, window_conversion_defaults},
    edit::Kind,
    uv::TextureSize,
};

pub(in crate::scene_view) fn show(
    ui: &mut egui::Ui,
    root: &std::path::Path,
    scene: &SceneDocument,
    reference: &AssetRef,
    value: &Value,
    status: &mut String,
) -> Option<(Value, AssetRef)> {
    let (source_kind, name) = reference.parts();
    if !matches!(source_kind, Kind::Image | Kind::Button | Kind::Toggle | Kind::Cycle) {
        return None;
    }
    let layout = scene.layout().ok()?;
    let node = layout.nodes.get(reference)?;
    if node.owner.is_some() {
        return None;
    }
    let mut result = None;
    ui.collapsing("種別変換", |ui| {
        let choices = if source_kind == Kind::Cycle {
            cycle_choices(node.data)
        } else {
            vec![
                ("画像へ（通常／OFF）".into(), Kind::Image, Some(ImageState::Idle)),
                ("画像へ（押下／ON）".into(), Kind::Image, Some(ImageState::Pressed)),
                ("ボタンへ".into(), Kind::Button, None),
                ("トグルへ".into(), Kind::Toggle, None),
                ("スライス画像へ".into(), Kind::Window, None),
                ("循環ボタンへ".into(), Kind::Cycle, None),
            ]
        };
        for (label, kind, state) in choices {
            if kind == source_kind
                || kind == Kind::Window && source_kind != Kind::Image
                || kind == Kind::Cycle && source_kind == Kind::Toggle
            {
                continue;
            }
            if ui.button(label).clicked()
                && rfd::MessageDialog::new().set_title("種別変換").set_description("選択中の要素の種別を変換しますか？ 元の種別に依存する設定は除去される場合があります。")
                    .set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes
            {
                let converted = if kind == Kind::Window {
                    (|| -> Result<SceneDocument, String> {
                        let source = image_source(node.data, PathUse::Runtime, false).map_err(|error| format!("{error:?}"))?;
                        let (pixels, _) = scene::image(root, source)?;
                        let texture = TextureSize::new(pixels.size[0], pixels.size[1]).ok_or("画像の幅または高さが不正です。")?;
                        let settings = window_conversion_defaults(node.data, texture).map_err(|error| format!("{error:?}"))?;
                        scene.convert_image_to_window(reference, texture, settings, scene::LIMITS).map_err(|error| format!("{error:?}"))
                    })()
                } else {
                    scene.convert_visual_asset(reference, kind, state, &groups::initial_choices(value, &std::collections::BTreeSet::from([reference.clone()]))).map_err(|error| format!("{error:?}"))
                };
                match converted.and_then(|next| scene::edited_value(value, next)) {
                    Ok(next) => {
                        if let Some(reference) = AssetRef::new(kind, name) {
                            result = Some((next, reference));
                            status.clear();
                        }
                    }
                    Err(error) => *status = error,
                }
            }
        }
    });
    result
}

fn cycle_choices(value: &Value) -> Vec<(String, Kind, Option<ImageState>)> {
    value["states"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, state)| Some((index, state["name"].as_str()?)))
        .flat_map(|(index, name)| {
            let state = Some(ImageState::Cycle(index));
            [
                (format!("画像へ（{name}）"), Kind::Image, state),
                (format!("ボタンへ（{name}）"), Kind::Button, state),
            ]
        })
        .collect()
}
