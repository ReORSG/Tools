use super::commands::clipboard;
use super::rendering::navigation;
use super::*;
use serde_json::json;
use std::fs;

#[test]
fn missing_visuals_are_dashed_and_other_assets_remain_editable() {
    let root = std::env::temp_dir().join(format!("tools-missing-visual-{}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        &[255u8; 64][..],
    )
    .unwrap();
    fs::write(root.join("assets/good.png"), png).unwrap();
    let good_hash = tools_platform::read::hash_at(&root, "assets/good.png").unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"good":{"file":{"name":"good.png","sha256":good_hash},"px":0,"py":0,"sx":1,"sy":1,"rotate":0},"missing":{"file":{"name":"missing.png","sha256":"a".repeat(64)},"px":50,"py":20,"sx":1,"sy":1,"rotate":0},"invalid":{"file":{"name":"bad.png","sha256":"b".repeat(64)},"px":-50,"py":20,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.good","ui.image.missing","ui.image.invalid"],"critical":[],"prefetch":[]});
    let path = "out/scene/sample.json";
    fs::write(root.join(path), value.to_string()).unwrap();
    let mut document = Document::open(&root, tools_desktop::Editor::Scene, path).unwrap();
    let mut editor = SceneEditor::default();
    let mut status = String::new();
    let ctx = egui::Context::default();
    let output = ctx.run(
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
    for name in ["good", "missing", "invalid"] {
        let reference = AssetRef::parse(&format!("ui.image.{name}")).unwrap();
        let asset = &editor.visuals.assets[&reference];
        assert_eq!(asset.failed, name != "good");
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == asset.texture.id())));
        if asset.failed {
            assert!(
                asset
                    .image
                    .pixels
                    .rgba
                    .chunks_exact(4)
                    .any(|pixel| pixel[3] == 0)
            );
            assert!(
                asset
                    .image
                    .pixels
                    .rgba
                    .chunks_exact(4)
                    .any(|pixel| pixel[3] == 255)
            );
        }
    }
    assert!(editor.error.contains("ui.image.missing"));
    assert!(editor.error.contains("ui.image.invalid"));
    assert!(!document.dirty());
    assert!(document.validate().is_err());
    let scene = SceneDocument::from_resolved_value(value, None).unwrap();
    let roots = [AssetRef::parse("ui.image.good").unwrap()]
        .into_iter()
        .collect();
    let mut destination = scene.clone();
    destination.scene = "other".into();
    destination.assets.ui.image.clear();
    destination.asset_order.clear();
    let (copied, selected) = clipboard::Clipboard::capture(&scene, &roots)
        .unwrap()
        .paste(&destination)
        .unwrap();
    assert_eq!(selected, roots);
    assert_eq!(
        copied.assets.ui.image["good"]["file"],
        scene.assets.ui.image["good"]["file"]
    );
    assert_eq!(
        copied.assets.ui.image["good"]["px"].as_f64(),
        scene.assets.ui.image["good"]["px"].as_f64()
    );
    assert_eq!(
        copied.assets.ui.image["good"]["py"].as_f64(),
        scene.assets.ui.image["good"]["py"].as_f64()
    );
    fs::remove_dir_all(root).unwrap();
}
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
    let mut value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    let image = json!({"file":"./assets/ui/test.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
    value["assets"]["ui"]["toggle button"]["switch"] = json!({"px":200,"py":0,"sx":20,"sy":20,"rotate":0,"default":"off","state":{"off":image,"on":image}});
    value["asset_order"]
        .as_array_mut()
        .unwrap()
        .push(json!("ui.toggle button.switch"));
    fs::write(
        root.join("out/scene/sample.json"),
        tools_desktop::encode_wire_scene(&root, value.clone())
            .unwrap()
            .to_string(),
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
        .visuals
        .assets
        .get(&AssetRef::parse("ui.image.test").unwrap())
        .unwrap();
    let texture = asset.texture.id();
    let image_meshes=output.shapes.iter().filter(|shape|matches!(&shape.shape,egui::Shape::Mesh(mesh) if mesh.texture_id==texture&&mesh.indices.len()==6)).count();
    assert_eq!(
        image_meshes, 4,
        "edit canvas and live preview both draw the shared image"
    );
    assert!(status.is_empty());
    assert!(!document.dirty());
    let toggle = AssetRef::parse("ui.toggle button.switch").unwrap();
    let toggle_texture = editor.visuals.assets[&toggle].texture.id();
    assert_eq!(
        texture, toggle_texture,
        "same source shares the GPU texture"
    );
    assert!(std::sync::Arc::ptr_eq(
        &asset.image.pixels.rgba,
        &editor.visuals.assets[&toggle].image.pixels.rgba
    ));
    let preview_point = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh)
                if mesh.texture_id == toggle_texture && mesh.calc_bounds().width() > 10.0 =>
            {
                Some(mesh.calc_bounds().center())
            }
            _ => None,
        })
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap();
    let before = document.text.clone();
    for pressed in [true, false] {
        let _ = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 760.0),
                )),
                events: vec![
                    egui::Event::PointerMoved(preview_point),
                    egui::Event::PointerButton {
                        pos: preview_point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
    }
    assert!(
        editor.preview_on.contains(toggle.as_str()),
        "right preview activates independently of the editing canvas"
    );
    assert_eq!(document.text, before);
    let editing_bounds = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh)
                if mesh.texture_id == toggle_texture && mesh.calc_bounds().width() > 10.0 =>
            {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .min_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap();
    let start = editing_bounds.center();
    let scale = f64::from(editing_bounds.width()) / 80.0;
    let mut positions = Vec::new();
    for (dx, dy, button) in [
        (0.0, 0.0, Some(true)),
        (45.0, -12.0, None),
        (65.0, -24.0, None),
        (90.0, -30.0, Some(false)),
    ] {
        let point = start + egui::vec2(dx, dy);
        let mut events = vec![egui::Event::PointerMoved(point)];
        if let Some(pressed) = button {
            events.push(egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let previous = document.text.clone();
        let _ = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 760.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
        if let Some(previous) = editor.history_previous(previous) {
            document.remember(previous);
        }
        let current: Value = serde_json::from_str(&document.text).unwrap();
        let record = &current["assets"]["ui"]["toggle button"]["switch"];
        positions.push((
            record["px"].as_f64().unwrap(),
            record["py"].as_f64().unwrap(),
        ));
    }
    assert_eq!(
        editor.editing.layers.selected.as_ref(),
        Some(&toggle),
        "drag selects the asset at the press origin even if the first movement leaves it"
    );
    assert!(
        positions.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "{positions:?}"
    );
    let last = positions.last().unwrap();
    assert!(
        (last.0 - (200.0 + 90.0 / scale)).abs() <= 1.0,
        "{positions:?}"
    );
    assert!((last.1 - 30.0 / scale).abs() <= 1.0, "{positions:?}");
    document.undo();
    assert_eq!(document.text, before, "one undo restores the whole drag");
    assert!(!document.can_undo());
    // Native winit delivers Copy/Paste, rather than Key C/V, to egui.
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 760.0),
            )),
            events: vec![egui::Event::Copy],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        },
    );
    assert!(
        editor.editing.clipboard.is_some(),
        "native Ctrl+C captures the selected asset"
    );
    assert!(output.platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == toggle.as_str())
    ));
    let previous = document.text.clone();
    let _ = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 760.0),
            )),
            events: vec![egui::Event::Paste(toggle.as_str().to_owned())],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        },
    );
    let pasted: Value = serde_json::from_str(&document.text).unwrap();
    assert!(
        pasted["assets"]["ui"]["toggle button"]
            .get("switch_2")
            .is_some(),
        "native Ctrl+V creates the copied asset"
    );
    document.remember(previous);
    document.undo();
    let center = editing_bounds.center();
    let screen = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1100.0, 760.0),
    ));
    for pressed in [true, false] {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(center),
                    egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
    }
    let previous = document.text.clone();
    let start_x = serde_json::from_str::<Value>(&previous).unwrap()["assets"]["ui"]["toggle button"]["switch"]["px"].as_f64().unwrap();
    for pressed in [true, false, true, false] {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
    }
    let end_x = serde_json::from_str::<Value>(&document.text).unwrap()["assets"]["ui"]["toggle button"]["switch"]["px"].as_f64().unwrap();
    assert_eq!(
        end_x,
        start_x + 2.0,
        "two consecutive arrow shortcuts move the selected asset"
    );
    document.remember(previous);
    document.undo();
    let empty = editing_bounds.center() + egui::vec2(-80.0, 35.0);
    let mut menu_visible = false;
    for pressed in [true, false] {
        let output = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 760.0),
                )),
                events: vec![
                    egui::Event::PointerMoved(empty),
                    egui::Event::PointerButton {
                        pos: empty,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
        menu_visible |= output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("素材を追加")));
    }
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
    menu_visible |= output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("素材を追加")));
    assert!(
        editor.editing.create_position.is_some(),
        "right click records the placement point"
    );
    assert!(menu_visible, "right click on the canvas opens the add menu");
    let layer_point = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "トグル  switch" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap();
    let screen = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1100.0, 760.0),
    ));
    let _ = context.run(
        egui::RawInput {
            screen_rect: screen,
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        },
    );
    for pressed in [true, false] {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(layer_point),
                    egui::Event::PointerButton {
                        pos: layer_point,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
    }
    let layer_output = context.run(
        egui::RawInput {
            screen_rect: screen,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        },
    );
    assert_eq!(editor.editing.layers.selected.as_ref(), Some(&toggle));
    for label in [
        "素材・UVを編集",
        "排他トグル設定",
        "名前をコピー（文字列）",
        "左右反転",
    ] {
        assert!(layer_output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text() == label)), "layer menu missing {label}");
    }
    let source = SceneDocument::from_resolved_value(value.clone(), None).unwrap();
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.image.test").unwrap()]);
    let mut clipboard = clipboard::Clipboard::capture(&source, &roots).unwrap();
    let (pasted, selected) = clipboard.paste(&source).unwrap();
    assert!(selected.contains(&AssetRef::parse("ui.image.test_2").unwrap()));
    assert_eq!(pasted.assets.ui.image["test_2"]["px"], 32.0);
    assert_eq!(pasted.assets.ui.image["test_2"]["py"], -32.0);
    assert_eq!(source.assets.ui.image.len(), 1);
    let mut layered = source.clone();
    layered
        .assets
        .ui
        .image
        .insert("front".into(), source.assets.ui.image["test"].clone());
    layered.asset_order.push("ui.image.front".into());
    layered.assets.ui.toggle.get_mut("switch").unwrap()["events"] = json!([{
        "type":"show",
        "asset":{"group":"image","name":"child","layer":1,"critical":false,"prefetch":false,
            "data":source.assets.ui.image["test"]}
    }]);
    let mut clipboard = clipboard::Clipboard::capture(&layered, &roots).unwrap();
    let (adjacent, _) = clipboard.paste(&layered).unwrap();
    assert_eq!(
        adjacent
            .layout()
            .unwrap()
            .layers
            .iter()
            .map(AssetRef::as_str)
            .collect::<Vec<_>>(),
        [
            "ui.image.test",
            "ui.image.test_2",
            "ui.image.child",
            "ui.toggle button.switch",
            "ui.image.front"
        ]
    );
    let mut overlay_source = source.clone();
    overlay_source.overlays = vec!["picker".into(), "unused".into()];
    overlay_source.assets.ui.button.insert(
        "open".into(),
        json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0,
            "state":{"idle":{"file":"./assets/ui/test.png"},"on push":{"file":"./assets/ui/test.png"}},
            "events":[{"type":"open_overlay","scene":"picker"}]}),
    );
    overlay_source.asset_order.push("ui.button.open".into());
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.button.open").unwrap()]);
    let mut clipboard = clipboard::Clipboard::capture(&overlay_source, &roots).unwrap();
    let mut destination = source.clone();
    destination.scene = "other".into();
    destination.overlays = vec!["existing".into()];
    let (pasted, _) = clipboard.paste(&destination).unwrap();
    assert_eq!(pasted.overlays, ["existing", "picker"]);
    pasted.validate_formal_fields().unwrap();
    let (pasted_again, _) = clipboard.paste(&pasted).unwrap();
    assert_eq!(pasted_again.overlays, pasted.overlays);
    destination.scene = "picker".into();
    assert!(clipboard.paste(&destination).is_err());
    let mut next = value.clone();
    next["scene"] = json!("next");
    fs::write(
        root.join("out/scene/next.json"),
        tools_desktop::encode_wire_scene(&root, next.clone())
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let original = document.text.clone();
    let original_pixels = editor.visuals.assets[&toggle].image.pixels.rgba.clone();
    editor.preview = true;
    editor.pending_scene = Some(SceneEditor::request_scene(
        &context,
        &root,
        scene_logic::transition::SceneName::new("next").unwrap(),
        SceneEditor::texture_pool(&editor.visuals.assets),
    ));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while editor.pending_scene.is_some() && std::time::Instant::now() < deadline {
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
        });
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(editor.pending_scene.is_none());
    assert!(std::sync::Arc::ptr_eq(
        &editor.visuals.assets[&toggle].image.pixels.rgba,
        &original_pixels
    ));
    let _ = context.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut document, &mut status));
    });
    assert_eq!(editor.file, "out/scene/next.json");
    assert_eq!(
        editor.visuals.assets[&toggle].texture.id(),
        toggle_texture,
        "scene transition reuses the GPU texture"
    );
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

#[test]
fn background_button_activates_preview_scene_transition() {
    let root = std::env::temp_dir().join(format!("tools-background-action-{}", std::process::id()));
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        &[255u8; 64][..],
    )
    .unwrap();
    fs::write(root.join("assets/ui/background.png"), png).unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{"main":{"file":"./assets/ui/background.png","button":{"transition":{"mode":"normal","scene":"next"}}}},"animation":{},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]});
    fs::write(
        root.join("out/scene/sample.json"),
        tools_desktop::encode_wire_scene(&root, value.clone())
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let mut next = value;
    next["scene"] = json!("next");
    next["assets"]["background"]["main"]["button"]["transition"] = json!({"mode":"back"});
    fs::write(
        root.join("out/scene/next.json"),
        tools_desktop::encode_wire_scene(&root, next.clone())
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let mut doc =
        Document::open(&root, tools_desktop::Editor::Scene, "out/scene/sample.json").unwrap();
    doc.validate().unwrap();
    doc.save("20261218_130000").unwrap();
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("out/scene/sample.json")).unwrap()).unwrap();
    assert_eq!(
        fs::read(root.join("out/scene/sample.json")).unwrap(),
        serde_json::to_vec(&saved).unwrap()
    );
    assert_eq!(
        saved["assets"]["background"]["main"]["file"]["sha256"],
        tools_core::resource::sha256(&fs::read(root.join("assets/ui/background.png")).unwrap())
    );
    let original = doc.text.clone();
    let mut editor = SceneEditor {
        preview: true,
        ..Default::default()
    };
    let context = egui::Context::default();
    let mut status = String::new();
    let screen = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1000.0, 700.0),
    ));
    let output = context.run(
        egui::RawInput {
            screen_rect: screen,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| editor.show(ui, &mut doc, &mut status));
        },
    );
    let background = AssetRef::parse("background.main").unwrap();
    let texture = editor.visuals.assets[&background].texture.id();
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
    for pressed in [true, false] {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(center),
                    egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut doc, &mut status));
            },
        );
    }
    assert!(
        editor.pending_scene.is_some(),
        "background click did not request transition: {status}"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while editor.pending_scene.is_some() && std::time::Instant::now() < deadline {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut doc, &mut status));
            },
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(editor.file, "out/scene/next.json");
    assert_eq!(doc.text, original);
    let destination = editor.destination.take().unwrap();
    let scene = SceneDocument::from_resolved_value(next, None).unwrap();
    let (prepared, _) = scene.prepare_editor(scene::LIMITS).unwrap();
    let _ = context.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            editor
                .activate_background(ui, &destination, &prepared, &background)
                .unwrap();
        });
    });
    editor.destination = Some(destination);
    assert!(editor.pending_back);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while editor.pending_scene.is_some() && std::time::Instant::now() < deadline {
        let _ = context.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut doc, &mut status));
            },
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(editor.file, "out/scene/sample.json");
    assert!(editor.scene_history.back_destination().is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scene_editor_draws_animation_in_both_canvases() {
    let root =
        std::env::temp_dir().join(format!("tools-native-animation-ui-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        vec![255u8; 64].as_slice(),
    )
    .unwrap();
    fs::write(root.join("assets/ui/test.png"), png).unwrap();
    let mut value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    fs::write(root.join("assets/ui/hero.plist"), r#"<plist><dict><key>frames</key><dict><key>test.png</key><dict><key>body.png</key><dict><key>frame</key><string>{{0,0},{4,4}}</string></dict></dict></dict></dict></plist>"#).unwrap();
    let export = json!({"config_file_path":[],"config_png_path":["test.png"],"armature_data":[{"name":"hero","bone_data":[{"name":"body","display_data":[{"name":"body.png","plist":"hero.plist"}]}]}],"animation_data":[{"name":"hero","mov_data":[{"name":"idle","dr":60,"lp":true,"mov_bone_data":[{"name":"body","frame_data":[{"fi":0,"dI":0}]}]}]}]});
    fs::write(root.join("assets/ui/test.ExportJson"), export.to_string()).unwrap();
    value["assets"]["animation"]["hero"] = json!({"file":"./assets/ui/test.ExportJson","key":"idle","px":100,"py":100,"sx":10,"sy":10,"rotate":0});
    value["asset_order"]
        .as_array_mut()
        .unwrap()
        .push(json!("animation.hero"));
    fs::write(
        root.join("out/scene/sample.json"),
        tools_desktop::encode_wire_scene(&root, value.clone())
            .unwrap()
            .to_string(),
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
    let animation = &editor.visuals.animations[&AssetRef::parse("animation.hero").unwrap()].1;
    let animation_texture = animation.textures().next().unwrap().1;
    let animation_meshes = output.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == animation_texture && mesh.indices.len() == 6)).count();
    assert_eq!(
        animation_meshes, 2,
        "both Scene canvases must draw the animation"
    );
    assert!(status.is_empty());
    fs::remove_dir_all(root).unwrap();
}
