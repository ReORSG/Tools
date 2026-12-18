use super::*;
use serde_json::json;
use std::fs;
#[test]
fn scene_editor_uploads_texture_and_draws_shared_plan() {
    let root = std::env::temp_dir().join(format!("tools-native-scene-ui-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        vec![255u8; 64].as_slice(),
    )
    .unwrap();
    fs::write(root.join("assets/ui/test.png"), png).unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    fs::write(
        root.join("out/scene/sample.json"),
        serde_json::to_string(&value).unwrap(),
    )
    .unwrap();
    let mut document =
        Document::open(&root, tools_desktop::Editor::Scene, "out/scene/sample.json").unwrap();
    let mut editor = SceneEditor::default();
    let mut status = String::new();
    let context = egui::Context::default();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 760.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        },
    );
    let asset = editor
        .assets
        .get(&AssetRef::parse("ui.image.test").unwrap())
        .unwrap();
    let texture = asset.texture.id();
    assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Mesh(mesh) if mesh.texture_id==texture&&mesh.indices.len()==6)));
    assert!(status.is_empty());
    assert!(!document.dirty());
    let source = SceneDocument::from_value(value.clone(), None).unwrap();
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.image.test").unwrap()]);
    let mut clipboard = clipboard::Clipboard::capture(&source, &roots).unwrap();
    let (pasted, selected) = clipboard.paste(&source).unwrap();
    assert!(selected.contains(&AssetRef::parse("ui.image.test_2").unwrap()));
    assert_eq!(pasted.assets.ui.image["test_2"]["px"], 32.0);
    assert_eq!(pasted.assets.ui.image["test_2"]["py"], -32.0);
    assert_eq!(source.assets.ui.image.len(), 1);
    let mut next = value.clone();
    next["scene"] = json!("next");
    fs::write(root.join("out/scene/next.json"), next.to_string()).unwrap();
    let original = document.text.clone();
    editor.preview = true;
    editor.destination = Some(
        navigation::load(
            &root,
            scene_logic::transition::SceneName::new("next").unwrap(),
        )
        .unwrap(),
    );
    editor.entering_preview_scene = true;
    let _ = context.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut document, &mut status));
    });
    assert_eq!(editor.file, "out/scene/next.json");
    assert_eq!(document.text, original);
    assert!(!document.dirty());
    assert!(
        navigation::load(
            &root,
            scene_logic::transition::SceneName::new("missing").unwrap()
        )
        .is_err()
    );
    fs::remove_dir_all(root).unwrap();
}
