use super::*;
use serde_json::json;
use std::fs;

#[test]
fn preview_order_and_input_follow_saved_overlay_order() {
    let root = std::env::temp_dir().join(format!("tools-overlay-preview-{}", std::process::id()));
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    let empty = |name: &str| json!({"version":2,"scene":name,"assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]});
    for (name, color) in [("hud", [255, 0, 0, 255]), ("picker", [0, 255, 0, 255])] {
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[32,32]}),
            color.repeat(32 * 32).as_slice(),
        )
        .unwrap();
        fs::write(root.join(format!("assets/ui/{name}.png")), png).unwrap();
        let mut layer = empty(name);
        let image =
            json!({"file":format!("./assets/ui/{name}.png"),"uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        layer["assets"]["ui"]["toggle button"]["switch"] = json!({"px":0,"py":0,"sx":10,"sy":10,"rotate":0,"default":"off","state":{"off":image,"on":image}});
        layer["asset_order"] = json!(["ui.toggle button.switch"]);
        fs::write(
            root.join(format!("out/scene/{name}.json")),
            layer.to_string(),
        )
        .unwrap();
    }
    let mut base = empty("base");
    base["overlays"] = json!(["hud", "picker"]);
    let image = json!({"file":"./assets/ui/hud.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
    base["assets"]["ui"]["toggle button"]["switch"] = json!({"px":0,"py":0,"sx":10,"sy":10,"rotate":0,"default":"off","state":{"off":image,"on":image}});
    base["asset_order"] = json!(["ui.toggle button.switch"]);
    fs::write(root.join("out/scene/base.json"), base.to_string()).unwrap();
    let mut document =
        Document::open(&root, tools_desktop::Editor::Scene, "out/scene/base.json").unwrap();
    let ctx = egui::Context::default();
    let reference = AssetRef::parse("ui.toggle button.switch").unwrap();
    let screen = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(900.0, 650.0),
    ));
    for expected in ["picker", "hud"] {
        let mut editor = SceneEditor {
            preview: true,
            ..Default::default()
        };
        let mut status = String::new();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
        assert!(status.is_empty(), "{status}");
        let textures: Vec<_> = editor
            .overlays
            .layers
            .iter()
            .map(|layer| layer.editor.visuals.assets[&reference].texture.id())
            .collect();
        let meshes: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if textures.contains(&mesh.texture_id) => {
                    Some((mesh.texture_id, mesh.calc_bounds().center()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            meshes.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            textures
        );
        let point = meshes.last().unwrap().1;
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    events: vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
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
        let active: Vec<_> = editor
            .overlays
            .layers
            .iter()
            .filter(|layer| layer.editor.preview_on.contains(reference.as_str()))
            .map(|layer| layer.branch.as_str())
            .collect();
        assert_eq!(active, [expected]);
        assert!(!editor.preview_on.contains(reference.as_str()));
        assert!(status.is_empty(), "{status}");
        let before = document.text.clone();
        editor.overlays.hidden.insert(expected.to_owned());
        let hidden = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| editor.show(ui, &mut document, &mut status));
            },
        );
        assert!(!hidden.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if Some(&mesh.texture_id) == textures.last())));
        assert_eq!(document.text, before);
        editor
            .overlays
            .hidden
            .extend(["hud".to_owned(), "picker".to_owned()]);
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    events: vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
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
        assert!(editor.preview_on.contains(reference.as_str()));
        assert_eq!(document.text, before);
        if expected == "picker" {
            base["overlays"] = json!(["picker", "hud"]);
            document.text = base.to_string();
            document.save("20261218_190000").unwrap();
            document =
                Document::open(&root, tools_desktop::Editor::Scene, "out/scene/base.json").unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&document.text).unwrap()["overlays"],
                json!(["picker", "hud"])
            );
        }
    }
    base["overlays"] = json!(["missing"]);
    document.text = base.to_string();
    assert!(document.validate().unwrap_err().contains("base -> missing"));
    let mut child =
        Document::open(&root, tools_desktop::Editor::Scene, "out/scene/hud.json").unwrap();
    let mut renamed: Value = serde_json::from_str(&child.text).unwrap();
    renamed["scene"] = json!("renamed_hud");
    child.text = renamed.to_string();
    child.save("20261218_190001").unwrap();
    let base = Document::open(&root, tools_desktop::Editor::Scene, "out/scene/base.json").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&base.text).unwrap()["overlays"],
        json!(["picker", "renamed_hud"])
    );
    fs::remove_dir_all(root).unwrap();
}
