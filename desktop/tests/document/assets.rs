use super::support::TestDir;
use std::fs;

#[test]
fn dictionary_disambiguates_matching_names_by_directory_and_hash() {
    use tools_desktop::dictionary;
    let root = TestDir::new("dictionary");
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
}

#[test]
fn native_xml_plist_adapter_preserves_tree_values() {
    let raw = br#"<?xml version="1.0"?><plist version="1.0"><dict><key>text</key><string>A &amp; B</string><key>number</key><integer>3</integer></dict></plist>"#;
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
fn motion_import_uses_shared_duration_and_workspace_path() {
    let root = TestDir::new("motion");
    fs::create_dir_all(root.join("assets")).unwrap();
    let file = root.join("assets/test.ExportJson");
    let fixture = br#"{"armature_data":[{"name":"hero","bone_data":[{"name":"body","x":10}]}],"animation_data":[{"name":"hero","mov_data":[{"name":"idle","dr":-1,"lp":1,"mov_bone_data":[{"name":"body","frame_data":[{"fi":3.5,"x":10,"dI":2},{"fi":0.5,"x":4,"dI":1}]}]}]}]}"#;
    fs::write(&file, fixture).unwrap();
    let asset =
        tools_desktop::other_documents::import_asset(&root, &file.to_string_lossy()).unwrap();
    assert_eq!(asset["armatures"]["hero"]["idle"]["duration"], 4);
    assert_eq!(asset["armatures"]["hero"]["idle"]["loop"], true);
    assert_eq!(
        tools_desktop::other_documents::motion_relative(&root, &file.to_string_lossy()).unwrap(),
        "assets/test.ExportJson"
    );
}

#[test]
fn gzip_embedded_atlas_draws_through_the_scene_image_resolver() {
    use scene_logic::asset::{AssetPath, ImageSource, PathUse, TextureStorage};
    let root = TestDir::new("gzip-atlas");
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
    let (pixels, _) = result.unwrap();
    assert_eq!(pixels.size, [1, 1]);
    assert_eq!(pixels.rgba.as_slice(), &[255, 0, 0, 255]);
}
