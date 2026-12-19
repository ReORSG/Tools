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
    assert!(!folder.join("formation.csv.20261218_130000.00.bak").exists());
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
    next["assets"]["ui"]["image"]["test"]["px"] = json!(30.5);
    let previous = std::mem::replace(
        &mut document.text,
        serde_json::to_string_pretty(&next).unwrap(),
    );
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
        30.5
    );
    let before = fs::read(root.join(file)).unwrap();
    assert_eq!(before, serde_json::to_vec(&next).unwrap());
    assert_eq!(document.text, serde_json::to_string_pretty(&next).unwrap());
    assert!(!document.dirty());
    let mut draft = next.clone();
    draft["assets"]["ui"]["image"]["test"]["texts"] = json!([{"text":"Preview","offset_x":0,"offset_y":0,"font":"./assets/fonts/ui.ttf","font_size":24,"color":"#FFFFFFFF"}]);
    document.text = draft.to_string();
    document.save("20261218_130001").unwrap();
    assert_eq!(
        fs::read(root.join(file)).unwrap(),
        serde_json::to_vec(&draft).unwrap()
    );
    document.text = draft.to_string();
    let mut invalid_text = draft.clone();
    invalid_text["assets"]["ui"]["image"]["test"]["texts"][0]["font_size"] = json!(0);
    document.text = invalid_text.to_string();
    assert!(document.validate().is_err());
    document.text = draft.to_string();
    document.save_draft().unwrap();
    let mut restored = Document::open(&root, Editor::Scene, file).unwrap();
    restored.restore_draft().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&restored.text).unwrap(),
        draft
    );
    next["assets"]["ui"]["image"]["test"]["uv"] = json!({"u0":0.01,"v0":0,"u1":0.02,"v1":1});
    document.text = serde_json::to_string(&next).unwrap();
    assert!(document.validate().is_err());
    let mut renamed =
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(root.join(file)).unwrap())
            .unwrap();
    renamed["scene"] = json!("renamed");
    document.text = serde_json::to_string(&renamed).unwrap();
    fs::write(root.join("out/scene/renamed.json"), "occupied").unwrap();
    assert!(document.save("20261218_130001").is_err());
    assert!(root.join(file).is_file());
    fs::remove_file(root.join("out/scene/renamed.json")).unwrap();
    document.save("20261218_130001").unwrap();
    assert_eq!(document.file, "out/scene/renamed.json");
    assert!(!root.join(file).exists());
    assert!(
        root.join("out/scene/sample.json.20261218_130001.00.bak")
            .exists()
    );
    document
        .relocate_scene("battle/guild", "renamed", "20261218_130002")
        .unwrap();
    assert_eq!(document.file, "out/scene/battle/guild/renamed.json");
    assert_eq!(
        tools_desktop::scene_catalog::resolve(&root, "renamed").unwrap(),
        document.file
    );
    let destination = root.join("scenes.zip");
    assert_eq!(
        tools_desktop::publication::export_scenes(&root, &destination).unwrap(),
        1
    );
    let archive = zip::ZipArchive::new(fs::File::open(destination).unwrap()).unwrap();
    assert_eq!(
        archive.file_names().collect::<Vec<_>>(),
        ["scene/battle/guild/renamed.json"]
    );
    drop(archive);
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
        &[vec!["1".into(), "聖王石".into(), "item.png".into()]],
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

#[test]
fn gacha_save_checks_character_master_revision() {
    use serde_json::json;
    let root = std::env::temp_dir().join(format!("tools-desktop-gacha-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("out/data/character")).unwrap();
    let master = "out/data/character/character_master.csv";
    let rows = json!([
        [1000, 0, 10, 100, 20, 30, 32, 0, 0, 0, 0, 0, 0, 0],
        [1001, 0, 10, 100, 20, 30, 32, 0, 0, 0, 0, 0, 0, 0],
        [1002, 0, 10, 100, 20, 30, 32, 0, 0, 0, 0, 0, 0, 0],
        [1003, 0, 10, 100, 20, 30, 32, 0, 0, 0, 0, 0, 0, 0],
        [1004, 0, 0, 100, 20, 30, 32, 0, 0, 0, 0, 0, 0, 0]
    ]);
    let csv = tools_core::character::encode_rows(&rows, Default::default()).unwrap();
    fs::write(root.join(master), &csv).unwrap();
    let mut document = Document::new_document(&root, Editor::Gacha, "rare").unwrap();
    document.text = json!({"R":[1000],"SR":[1001],"SSR":[1002],"UR":[1003]}).to_string();
    assert!(document.validate().is_err());
    document.set_master(master).unwrap();
    let valid = document.text.clone();
    document.text = json!({"R":[1004],"SR":[1001],"SSR":[1002],"UR":[1003]}).to_string();
    assert!(document.validate().unwrap_err().contains("BP=0"));
    document.text = valid;
    document.save("20261218_130000").unwrap();
    fs::write(root.join(master), format!("{csv}\n")).unwrap();
    assert!(document.validate().is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn motion_import_uses_shared_duration_and_workspace_path() {
    let root = std::env::temp_dir().join(format!("tools-desktop-motion-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    let file = root.join("assets/test.ExportJson");
    let fixture=br#"{"armature_data":[{"name":"hero","bone_data":[{"name":"body","x":10}]}],"animation_data":[{"name":"hero","mov_data":[{"name":"idle","dr":-1,"lp":1,"mov_bone_data":[{"name":"body","frame_data":[{"fi":3.5,"x":10,"dI":2},{"fi":0.5,"x":4,"dI":1}]}]}]}]}"#;
    fs::write(&file, fixture).unwrap();
    let asset =
        tools_desktop::other_documents::import_asset(&root, &file.to_string_lossy()).unwrap();
    assert_eq!(asset["armatures"]["hero"]["idle"]["duration"], 4);
    assert_eq!(asset["armatures"]["hero"]["idle"]["loop"], true);
    assert_eq!(
        tools_desktop::other_documents::motion_relative(&root, &file.to_string_lossy()).unwrap(),
        "assets/test.ExportJson"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_publication_preserves_sources_and_verifies_zip() {
    use std::{collections::BTreeMap, io::Read};
    use tools_core::public_data::Options;
    let root =
        std::env::temp_dir().join(format!("tools-desktop-publication-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let baseline: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../rust_core/tests/fixtures/phase2b_baseline.json"
    ))
    .unwrap();
    let sources: BTreeMap<String, Vec<u8>> =
        serde_json::from_value(baseline["public"]["input_bytes"].clone()).unwrap();
    for (name, bytes) in &sources {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::create_dir_all(root.join("assets/a")).unwrap();
    fs::create_dir_all(root.join("assets/b")).unwrap();
    fs::write(root.join("assets/a/sample.png"), b"one").unwrap();
    fs::write(root.join("assets/b/sample.png"), b"two").unwrap();
    let options = Options {
        include_quests: true,
        include_dictionaries: true,
        ..Default::default()
    };
    let destination = root.join("public.zip");
    let count = tools_desktop::publication::export(&root, &destination, &options).unwrap();
    let original_zip = fs::read(&destination).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&original_zip)).unwrap();
    assert_eq!(archive.len(), count);
    let mut manifest = Vec::new();
    archive
        .by_name("game_assets_manifest.json")
        .unwrap()
        .read_to_end(&mut manifest)
        .unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    for entry in manifest["files"].as_array().unwrap() {
        let name = entry["path"]
            .as_str()
            .unwrap()
            .strip_prefix("./assets/")
            .unwrap();
        let mut bytes = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(entry["sha256"], tools_platform::read::digest(&bytes));
        assert_eq!(entry["size_bytes"], bytes.len());
        if let Some(expected) = baseline["public"]["outputs"].get(name)
            && !name.starts_with("dict/")
        {
            assert_eq!(
                bytes,
                serde_json::from_value::<Vec<u8>>(expected.clone()).unwrap()
            );
        }
    }
    for (name, bytes) in sources {
        assert_eq!(fs::read(root.join(name)).unwrap(), bytes);
    }
    assert!(!root.join("out/dict").exists());
    assert!(tools_desktop::publication::export(&root, &destination, &options).is_err());
    assert_eq!(fs::read(&destination).unwrap(), original_zip);
    let routes = root.join("out/data/quest/quest_routes.json");
    fs::create_dir_all(routes.parent().unwrap()).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    fs::write(
        root.join("out/scene/quest_select.json"),
        br#"{"version":2,"scene":"quest_select","assets":{"ui":{"button":{"start":{}}}}}"#,
    )
    .unwrap();
    fs::write(&routes, br#"{"start":1}"#).unwrap();
    let planned = tools_desktop::publication::plan(&root, &options).unwrap();
    assert_eq!(
        planned.outputs["data/quest/quest_routes.json"],
        br#"{"start":1}"#
    );
    fs::write(&routes, br#"{"missing":1}"#).unwrap();
    let invalid = root.join("invalid.zip");
    assert!(tools_desktop::publication::export(&root, &invalid, &options).is_err());
    assert!(!invalid.exists());
    fs::remove_dir_all(root).unwrap();
}
