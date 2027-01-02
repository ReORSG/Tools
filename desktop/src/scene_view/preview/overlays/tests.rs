use super::*;
use serde_json::json;

use crate::scene_view::tests::{SceneHarness, scene_workspace, write_png, write_scene};

fn preview(root: PathBuf) -> SceneHarness {
    let mut h = SceneHarness::from_root(root, "out/scene/base.json");
    h.editor.preview = true;
    h.screen = egui::vec2(900., 650.);
    h
}

fn hover_and_click(h: &mut SceneHarness, point: egui::Pos2) {
    h.frame(vec![egui::Event::PointerMoved(point)]);
    h.click(point);
}

fn modal_scene() -> SceneHarness {
    let root = scene_workspace("overlay-modal");
    write_png(&root, "assets/ui/button.png", 32, [255; 4]);
    let make = |name: &str, event: Value| {
        json!({
            "version":2,"scene":name,"assets":{"bgm":{},"se":{},"background":{},"animation":{},
            "ui":{"image":{},"window":{},"toggle button":{},"button":{"action":{
                "px":0,"py":0,"sx":2,"sy":2,"rotate":0,
            "state":{"idle":{"file":"./assets/ui/button.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}},
                "on push":{"file":"./assets/ui/button.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}}},
                "events":[event]}}}},"asset_order":["ui.button.action"],"critical":[],"prefetch":[]
        })
    };
    let mut base = make("base", json!({"type":"open_overlay","scene":"child"}));
    base["overlays"] = json!(["child"]);
    let mut child = make("child", json!({"type":"close_overlay"}));
    child["overlay_options"] = json!({"close_on_outside_tap":true,"dim_below":true,
        "window_bounds":{"px":0,"py":0,"width":100,"height":100}});
    write_scene(&root, base);
    write_scene(&root, child);
    preview(root)
}

#[test]
fn overlay_button_and_outside_tap_open_and_close_modal_layer() {
    let mut h = modal_scene();
    let output = h.frame(vec![]);
    assert!(!h.editor.overlays.layers[0].opened);
    let reference = AssetRef::parse("ui.button.action").unwrap();
    let texture = h.editor.visuals.assets[&reference].texture.id();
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
    hover_and_click(&mut h, center);
    assert!(h.editor.overlays.layers[0].opened, "{}", h.status);
    h.frame(vec![]);
    assert_eq!(
        h.editor.overlays.layers[0].editor.visuals.assets[&reference]
            .texture
            .id(),
        texture
    );
    let outside = center + egui::vec2(100., 0.);
    let drag_end = outside + egui::vec2(60., 0.);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![
        egui::Event::PointerMoved(outside),
        button(outside, true),
    ]);
    h.frame(vec![egui::Event::PointerMoved(drag_end)]);
    h.frame(vec![button(drag_end, false)]);
    assert!(
        h.editor.overlays.layers[0].opened,
        "drag must not close an overlay"
    );
    h.editor.overlays.layers[0].options.close_on_outside_tap = false;
    hover_and_click(&mut h, outside);
    assert!(
        h.editor.overlays.layers[0].opened,
        "disabled outside closing must consume input"
    );
    h.editor.overlays.layers[0].options.close_on_outside_tap = true;
    hover_and_click(&mut h, outside);
    assert!(!h.editor.overlays.layers[0].opened, "{}", h.status);
    assert!(h.editor.overlays.layers[0].editor.visuals.assets.is_empty());
    hover_and_click(&mut h, center);
    assert!(h.editor.overlays.layers[0].opened);
    hover_and_click(&mut h, center);
    assert!(!h.editor.overlays.layers[0].opened, "{}", h.status);
    assert!(h.status.is_empty(), "{}", h.status);
}

fn stacked_overlays(label: &str) -> (SceneHarness, Value) {
    let root = scene_workspace(label);
    let layer = |name: &str, color| {
        write_png(&root, &format!("assets/ui/{name}.png"), 32, color);
        let image =
            json!({"file":format!("./assets/ui/{name}.png"),"uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        let switch = json!({"px":0,"py":0,"sx":10,"sy":10,"rotate":0,"default":"off","state":{"off":image,"on":image}});
        json!({
            "version":2,"scene":name,"assets":{"bgm":{},"se":{},"background":{},"animation":{},
                "ui":{"image":{},"button":{},"toggle button":{"switch":switch},"window":{}}},
            "asset_order":["ui.toggle button.switch"],"critical":[],"prefetch":[]
        })
    };
    write_scene(&root, layer("hud", [255, 0, 0, 255]));
    write_scene(&root, layer("picker", [0, 255, 0, 255]));
    let mut base = layer("base", [0, 0, 255, 255]);
    base["overlays"] = json!(["hud", "picker"]);
    write_scene(&root, base.clone());
    (preview(root), base)
}

fn check_overlay_input(h: &mut SceneHarness, expected: &str) {
    let reference = AssetRef::parse("ui.toggle button.switch").unwrap();
    h.frame(vec![]);
    assert!(h.status.is_empty(), "{}", h.status);
    assert!(
        h.editor
            .overlays
            .layers
            .iter()
            .all(|layer| layer.editor.visuals.assets.is_empty())
    );
    h.editor.overlays.apply(
        None,
        vec![
            OverlayAction::Open("hud".into()),
            OverlayAction::Open("picker".into()),
        ],
        &h.context,
    );
    let output = h.frame(vec![]);
    let textures: Vec<_> = h
        .editor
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
    h.click(point);
    let active: Vec<_> = h
        .editor
        .overlays
        .layers
        .iter()
        .filter(|layer| layer.editor.preview_on.contains(reference.as_str()))
        .map(|layer| layer.branch.as_str())
        .collect();
    assert_eq!(active, [expected]);
    assert!(!h.editor.preview_on.contains(reference.as_str()));
    assert!(h.status.is_empty(), "{}", h.status);
    let before = h.document.text.clone();
    let index = h
        .editor
        .overlays
        .layers
        .iter()
        .position(|layer| layer.branch == expected)
        .unwrap();
    h.editor.overlays.close(index);
    let hidden = h.frame(vec![]);
    assert!(!hidden.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if Some(&mesh.texture_id) == textures.last())));
    assert_eq!(h.document.text, before);
    h.editor.overlays.close(0);
    h.editor.overlays.close(1);
    h.click(point);
    assert!(h.editor.preview_on.contains(reference.as_str()));
    assert_eq!(h.document.text, before);
}

#[test]
fn preview_order_and_input_follow_saved_overlay_order() {
    let (mut h, mut base) = stacked_overlays("order");
    check_overlay_input(&mut h, "picker");
    base["overlays"] = json!(["picker", "hud"]);
    h.document.text = base.to_string();
    h.document.save("20261218_190000").unwrap();
    h.document =
        Document::open(&h.root, tools_desktop::Editor::Scene, "out/scene/base.json").unwrap();
    h.editor = SceneEditor {
        preview: true,
        ..Default::default()
    };
    assert_eq!(
        serde_json::from_str::<Value>(&h.document.text).unwrap()["overlays"],
        json!(["picker", "hud"])
    );
    check_overlay_input(&mut h, "hud");
}

#[test]
fn overlay_validation_reports_missing_children() {
    let (mut h, mut base) = stacked_overlays("missing");
    base["overlays"] = json!(["missing"]);
    h.document.text = base.to_string();
    assert!(
        h.document
            .validate()
            .unwrap_err()
            .contains("base -> missing")
    );
}

#[test]
fn renaming_an_overlay_updates_parent_order() {
    let (h, _) = stacked_overlays("rename");
    let mut child =
        Document::open(&h.root, tools_desktop::Editor::Scene, "out/scene/hud.json").unwrap();
    let mut renamed: Value = serde_json::from_str(&child.text).unwrap();
    renamed["scene"] = json!("renamed_hud");
    child.text = renamed.to_string();
    child.save("20261218_190001").unwrap();
    let base =
        Document::open(&h.root, tools_desktop::Editor::Scene, "out/scene/base.json").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&base.text).unwrap()["overlays"],
        json!(["renamed_hud", "picker"])
    );
}
