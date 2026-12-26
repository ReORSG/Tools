use super::super::rendering::navigation;
use super::*;

#[test]
fn preview_transition_reuses_pixels_and_texture_without_changing_document() {
    let mut h = SceneHarness::open("transition", sample(), "test.png");
    h.frame(vec![]);
    let toggle = toggle_ref();
    let toggle_texture = h.editor.visuals.assets[&toggle].texture.id();
    let mut next = sample();
    next["scene"] = json!("next");
    write_scene(&h.root, next);
    let original = h.document.text.clone();
    let original_pixels = h.editor.visuals.assets[&toggle].image.pixels.rgba.clone();
    h.editor.preview = true;
    h.editor.pending_scene = Some(SceneEditor::request_scene(
        &h.context,
        &h.root,
        scene_logic::transition::SceneName::new("next").unwrap(),
        SceneEditor::texture_pool(&h.editor.visuals.assets),
    ));
    h.wait_for_scene();
    assert!(std::sync::Arc::ptr_eq(
        &h.editor.visuals.assets[&toggle].image.pixels.rgba,
        &original_pixels
    ));
    h.frame(vec![]);
    assert_eq!(h.editor.file, "out/scene/next.json");
    assert_eq!(
        h.editor.visuals.assets[&toggle].texture.id(),
        toggle_texture,
        "scene transition reuses the GPU texture"
    );
    assert_eq!(h.document.text, original);
    assert!(!h.document.dirty());
    assert!(
        navigation::load(
            &h.root,
            scene_logic::transition::SceneName::new("missing").unwrap()
        )
        .is_err()
    );
}

#[test]
fn background_button_activates_preview_scene_transition() {
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{"main":{"file":"./assets/ui/background.png","button":{"transition":{"mode":"normal","scene":"next"}}}},"animation":{},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]});
    let mut h = SceneHarness::open("background", value.clone(), "background.png");
    let mut next = value;
    next["scene"] = json!("next");
    next["assets"]["background"]["main"]["button"]["transition"] = json!({"mode":"back"});
    write_scene(&h.root, next.clone());
    h.document.validate().unwrap();
    h.document.save("20261218_130000").unwrap();
    let bytes = fs::read(h.root.join("out/scene/sample.json")).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(bytes, serde_json::to_vec(&saved).unwrap());
    assert_eq!(
        saved["assets"]["background"]["main"]["file"]["sha256"],
        tools_core::resource::sha256(&fs::read(h.root.join("assets/ui/background.png")).unwrap())
    );
    let original = h.document.text.clone();
    h.editor.preview = true;
    h.screen = egui::vec2(1000.0, 700.0);
    let output = h.frame(vec![]);
    let background = AssetRef::parse("background.main").unwrap();
    let texture = h.editor.visuals.assets[&background].texture.id();
    let center = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture => {
                Some(mesh.calc_bounds().center())
            }
            _ => None,
        })
        .unwrap();
    h.click(center);
    assert!(h.editor.pending_scene.is_some(), "{}", h.status);
    h.wait_for_scene();
    assert_eq!(h.editor.file, "out/scene/next.json");
    assert_eq!(h.document.text, original);
    let destination = h.editor.destination.take().unwrap();
    let scene = SceneDocument::from_resolved_value(next, None).unwrap();
    let (prepared, _) = scene.prepare_editor(scene::LIMITS).unwrap();
    let _ = h.context.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            h.editor
                .activate_background(ui, &destination, &prepared, &background)
                .unwrap();
        });
    });
    h.editor.destination = Some(destination);
    assert!(h.editor.pending_back);
    h.wait_for_scene();
    assert_eq!(h.editor.file, "out/scene/sample.json");
    assert!(h.editor.scene_history.back_destination().is_none());
}
