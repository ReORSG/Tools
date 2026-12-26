use super::commands::clipboard;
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
mod editor_input;
mod paste;
mod transitions;

fn sample() -> Value {
    let mut value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    let image = json!({"file":"./assets/ui/test.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
    value["assets"]["ui"]["toggle button"]["switch"] = json!({"px":200,"py":0,"sx":20,"sy":20,"rotate":0,"default":"off","state":{"off":image,"on":image}});
    value["asset_order"]
        .as_array_mut()
        .unwrap()
        .push(json!("ui.toggle button.switch"));

    value
}

pub(super) struct SceneHarness {
    pub(super) editor: SceneEditor,
    pub(super) document: Document,
    pub(super) status: String,
    pub(super) context: egui::Context,
    pub(super) screen: egui::Vec2,
    pub(super) root: std::path::PathBuf,
}

impl Drop for SceneHarness {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

impl SceneHarness {
    fn open(label: &str, value: Value, image: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("tools-native-scene-{label}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(root.join("assets/ui")).unwrap();
        fs::create_dir_all(root.join("out/scene")).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        fs::write(root.join("assets/ui").join(image), png).unwrap();
        write_scene(&root, value);
        Self::from_root(root, "out/scene/sample.json")
    }

    pub(super) fn from_root(root: std::path::PathBuf, path: &str) -> Self {
        let document = Document::open(&root, tools_desktop::Editor::Scene, path).unwrap();
        Self {
            editor: SceneEditor::default(),
            document,
            status: String::new(),
            context: egui::Context::default(),
            screen: egui::vec2(1100.0, 760.0),
            root,
        }
    }

    pub(super) fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.screen)),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.editor.show(ui, &mut self.document, &mut self.status)
                });
            },
        )
    }

    fn pointer(
        &mut self,
        point: egui::Pos2,
        button: egui::PointerButton,
        pressed: Option<bool>,
    ) -> egui::FullOutput {
        let mut events = vec![egui::Event::PointerMoved(point)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos: point,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        self.frame(events)
    }

    pub(super) fn click(&mut self, point: egui::Pos2) {
        for pressed in [true, false] {
            self.pointer(point, egui::PointerButton::Primary, Some(pressed));
        }
    }

    fn key(&mut self, key: egui::Key, pressed: bool) {
        self.frame(vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
    }

    fn wait_for_scene(&mut self) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while self.editor.pending_scene.is_some() && std::time::Instant::now() < deadline {
            self.frame(vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(self.editor.pending_scene.is_none(), "{}", self.status);
    }
}

fn write_scene(root: &std::path::Path, value: Value) {
    let path = root
        .join("out/scene")
        .join(format!("{}.json", value["scene"].as_str().unwrap()));
    fs::write(
        path,
        tools_desktop::encode_wire_scene(root, value)
            .unwrap()
            .to_string(),
    )
    .unwrap();
}

fn toggle_ref() -> AssetRef {
    AssetRef::parse("ui.toggle button.switch").unwrap()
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
