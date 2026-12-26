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
        "{}\n1,Initial★110,,1,NONE,,,,,,,,\n",
        tools_core::formation::HEADERS.join(",")
    );
    fs::write(root.join(file), &original).unwrap();
    assert_eq!(Editor::Formation.files(&root).unwrap(), vec![file]);
    let mut document = Document::open(&root, Editor::Formation, file).unwrap();
    assert!(!document.dirty());
    document.text = original.replace("★110", "★1");
    assert!(document.validate().is_err());
    assert!(document.save("20261218_130000").is_err());
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), original);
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

#[path = "document/scene.rs"]
mod scene;

#[test]
fn offline_item_save_writes_the_encoded_master() {
    use tools_desktop::master;
    let root = std::env::temp_dir().join(format!("tools-desktop-master-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = tools_core::tool_catalog::default_master_path("offline_item").unwrap();
    let csv = tools_core::csv::encode(
        master::columns(Editor::OfflineItem).unwrap(),
        &[vec!["1".into(), "聖王石".into(), "item.png".into()]],
        false,
        false,
        tools_core::csv::MAX_BYTES,
    )
    .unwrap();
    let mut document = Document::create(&root, Editor::OfflineItem, &file, csv.clone()).unwrap();
    document.save("20261218_130000").unwrap();
    assert!(!document.dirty());
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), csv);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dictionary_disambiguates_matching_names_by_directory_and_hash() {
    use tools_desktop::dictionary;
    let root =
        std::env::temp_dir().join(format!("tools-desktop-dictionary-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets/a")).unwrap();
    fs::create_dir_all(root.join("assets/b")).unwrap();
    fs::write(root.join("assets/a/same.png"), b"a").unwrap();
    fs::write(root.join("assets/b/same.png"), b"b").unwrap();
    let preview = dictionary::preview(&root).unwrap();
    assert_eq!(preview.summary["files"], 2);
    dictionary::generate(&root, &preview, "20261218_130000").unwrap();
    let output: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("out/dict/png/assets_dict.json")).unwrap())
            .unwrap();
    assert_eq!(
        output["directories"],
        serde_json::json!(["./assets/a", "./assets/b"])
    );
    assert_eq!(output["files"]["same.png"], serde_json::json!([0, 1]));
    assert_eq!(
        output["hash_groups"]["same.png"].as_object().unwrap().len(),
        2
    );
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
    fs::create_dir_all(root.join("out/assets/data/character")).unwrap();
    let master = "out/assets/data/character/character_master.csv";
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
    let entries = manifest["files"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry["kind"] == "asset_dictionary")
            .count(),
        13
    );
    for extension in ["otf", "ttc", "ttf"] {
        let path = format!("./assets/dict/{extension}/assets_dict.json");
        assert!(entries.iter().any(|entry| entry["path"] == path));
    }
    for entry in entries {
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
    fs::create_dir_all(root.join("out/scene/quest")).unwrap();
    fs::write(
        root.join("out/scene/quest/quest_select.json"),
        br#"{"version":2,"scene":"quest/quest_select","assets":{"ui":{"button":{"start":{}}}}}"#,
    )
    .unwrap();
    fs::write(&routes, br#"{"start":1}"#).unwrap();
    let planned = tools_desktop::publication::plan(&root, &options).unwrap();
    assert_eq!(
        planned.outputs["data/quest/quest_routes.json"],
        br#"{"start":1}"#
    );
    let story_directory = root.join("assets/memorial/page/episode");
    fs::create_dir_all(&story_directory).unwrap();
    for page in tools_core::quest_routes::STORY_PAGES {
        let row = if page.file == "EpisodeMainPage1.html" {
            r#"<div class="intervalSubArea"><div class="storyTitle">Example episode</div><a href="AdvRedirectPage.html?sid=11101&storyIndex=0"></a></div>"#
        } else {
            ""
        };
        fs::write(story_directory.join(page.file), format!(r#"<div class="intervalMainArea"><div class="toggleTitle"><p>Example chapter</p></div>{row}</div><!--intervalMainArea-->"#)).unwrap();
    }
    fs::write(story_directory.join("AdvPlayPage11101-1.html"), b"").unwrap();
    fs::copy(
        root.join("out/quest/1.json"),
        root.join("out/quest/11101.json"),
    )
    .unwrap();
    assert!(tools_desktop::publication::plan(&root, &options).is_err());
    fs::write(&routes, br#"{"start":1,"story/11101":11101}"#).unwrap();
    let planned = tools_desktop::publication::plan(&root, &options).unwrap();
    assert_eq!(
        planned.outputs["data/quest/quest_routes.json"],
        br#"{"start":1,"story/11101":11101}"#
    );
    assert!(
        !planned
            .outputs
            .keys()
            .any(|path| path.contains("memorial/page/episode"))
    );
    fs::write(&routes, br#"{"missing":1}"#).unwrap();
    let invalid = root.join("invalid.zip");
    assert!(tools_desktop::publication::export(&root, &invalid, &options).is_err());
    assert!(!invalid.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn gzip_embedded_atlas_draws_through_the_scene_image_resolver() {
    use scene_logic::asset::{AssetPath, ImageSource, PathUse, TextureStorage};
    let root = std::env::temp_dir().join(format!("tools-gzip-atlas-{}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    // A synthetic one-pixel red PNG, gzip compressed and stored as plist data.
    let plist = r#"<plist version="1.0"><dict>
        <key>frames</key><dict><key>red</key><dict>
        <key>frame</key><string>{{0,0},{1,1}}</string>
        <key>sourceSize</key><string>{1,1}</string>
        <key>offset</key><string>{0,0}</string>
        <key>rotated</key><false/></dict></dict>
        <key>metadata</key><dict><key>textureImageData</key><data>H4sIAAAAAAACCusM8HPn5ZLiYmBg4PX0cAkC0owgzMEGJOVFj3SCJVwcQyrmJP84f+CDPAMrA+P/zpm2skAJBk9XP5d1TglNADlhCmtGAAAA</data></dict>
        </dict></plist>"#;
    fs::write(root.join("assets/sheet.plist"), plist).unwrap();
    let path = AssetPath::new("./assets/sheet.plist", PathUse::Authoring).unwrap();
    let result = tools_desktop::scene::image(
        &root,
        ImageSource::PlistSprite {
            path,
            sprite: "red",
            texture: Some(TextureStorage::Embedded),
        },
    );
    fs::remove_dir_all(root).unwrap();
    let (pixels, _) = result.unwrap();
    assert_eq!(pixels.size, [1, 1]);
    assert_eq!(pixels.rgba.as_slice(), &[255, 0, 0, 255]);
}
