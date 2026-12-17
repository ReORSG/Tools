use std::fs;
use tools_desktop::{Document, Editor};

#[test]
fn editor_save_validates_and_preserves_external_changes() {
    let root = std::env::temp_dir().join(format!("tools-desktop-document-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let folder = root.join("out/data/formation");
    fs::create_dir_all(&folder).unwrap();
    let file = "out/data/formation/formation.csv";
    let original = format!(
        "{}\n1,Initial,,1,NONE,,,,,,,,\n",
        tools_core::formation::HEADERS.join(",")
    );
    fs::write(root.join(file), &original).unwrap();
    assert_eq!(Editor::Formation.files(&root).unwrap(), vec![file]);
    let mut document = Document::open(&root, Editor::Formation, file).unwrap();
    assert!(!document.dirty());
    document.text = original.replace("Initial", "Changed");
    assert!(document.dirty());
    document.validate().unwrap();
    document.save("20261218_130000").unwrap();
    assert!(!document.dirty());
    assert_eq!(
        fs::read_to_string(folder.join("formation.csv.20261218_130000.00.bak")).unwrap(),
        original
    );
    document.text = document.text.replace("Changed", "Later");
    fs::write(root.join(file), "external").unwrap();
    assert!(document.save("20261218_130001").is_err());
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), "external");
    assert!(document.dirty());
    assert!(Document::open(&root, Editor::Quest, file).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scene_material_validation_and_save_use_the_same_resource_geometry() {
    use serde_json::json;
    let root = std::env::temp_dir().join(format!("tools-desktop-scene-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        vec![255u8; 64].as_slice(),
    )
    .unwrap();
    fs::write(root.join("assets/ui/test.png"), png).unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    let file = "out/scene/sample.json";
    fs::write(root.join(file), serde_json::to_string(&value).unwrap()).unwrap();
    let mut document = Document::open(&root, Editor::Scene, file).unwrap();
    document.validate().unwrap();
    let mut next = value.clone();
    next["assets"]["ui"]["image"]["test"]["px"] = json!(30);
    let previous = std::mem::replace(&mut document.text, serde_json::to_string(&next).unwrap());
    document.remember(previous);
    document.undo();
    assert!(!document.dirty());
    document.redo();
    assert!(document.dirty());
    document.save_draft().unwrap();
    let mut restored = Document::open(&root, Editor::Scene, file).unwrap();
    restored.restore_draft().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&restored.text).unwrap(),
        serde_json::from_str::<serde_json::Value>(&document.text).unwrap()
    );
    document.save("20261218_130000").unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(root.join(file)).unwrap())
            .unwrap()["assets"]["ui"]["image"]["test"]["px"],
        30
    );
    next["assets"]["ui"]["image"]["test"]["uv"] = json!({"u0":0.01,"v0":0,"u1":0.02,"v1":1});
    document.text = serde_json::to_string(&next).unwrap();
    assert!(document.validate().is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn master_and_dictionary_use_existing_rust_encoders() {
    use tools_desktop::{dictionary, master};
    let root = std::env::temp_dir().join(format!("tools-desktop-master-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets/a")).unwrap();
    fs::create_dir_all(root.join("assets/b")).unwrap();
    fs::write(root.join("assets/a/same.png"), b"a").unwrap();
    fs::write(root.join("assets/b/same.png"), b"b").unwrap();
    let file = tools_core::tool_catalog::default_master_path("offline_item").unwrap();
    let csv = tools_core::csv::encode(
        master::columns(Editor::OfflineItem).unwrap(),
        &[vec!["1".into(), "聖王石".into(), "Description".into()]],
        false,
        false,
        tools_core::csv::MAX_BYTES,
    )
    .unwrap();
    let mut document = Document::create(&root, Editor::OfflineItem, &file, csv).unwrap();
    document.save("20261218_130000").unwrap();
    assert!(!document.dirty());
    let preview = dictionary::preview(&root).unwrap();
    assert_eq!(preview.summary["files"], 2);
    dictionary::generate(&root, &preview, "20261218_130000").unwrap();
    let output: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("out/dict/png/assets_dict.json")).unwrap())
            .unwrap();
    assert_eq!(output["same.png"]["paths"].as_object().unwrap().len(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_xml_plist_adapter_preserves_tree_values() {
    let raw=br#"<?xml version="1.0"?><plist version="1.0"><dict><key>text</key><string>A &amp; B</string><key>number</key><integer>3</integer></dict></plist>"#;
    let parsed = tools_desktop::plist::parse(raw).unwrap();
    let scene_logic::plist::Value::Object(values) = parsed.as_ref() else {
        panic!("expected dictionary")
    };
    assert_eq!(
        values["text"].as_ref(),
        &scene_logic::plist::Value::String("A & B".into())
    );
}

#[test]
#[ignore = "requires native GPU adapter"]
fn gpu_scene_quad_respects_scissor_and_blend() {
    let pixels = [255, 0, 0, 255];
    let digest = tools_platform::read::digest(&pixels);
    let vertices = [
        [-1.0, 1.0, 0.0, 0.0],
        [-1.0, -1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0, 0.0],
        [1.0, 1.0, 1.0, 0.0],
        [-1.0, -1.0, 0.0, 1.0],
        [1.0, -1.0, 1.0, 1.0],
    ];
    let quad = tools_platform::gpu::SceneQuad {
        size: [1, 1],
        pixels: &pixels,
        digest: &digest,
        vertices,
        tint: [1.0; 4],
        blend: [770, 771],
        scissor: [1, 0, 1, 2],
    };
    let mut renderer = tools_platform::gpu::Renderer::new().unwrap();
    let result = renderer.draw_scene([2, 2], &[quad]).unwrap();
    assert_eq!(
        result,
        [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255]
    );
}
