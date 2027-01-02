use super::support::TestDir;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use tools_desktop::{Document, Editor};

#[path = "scene/rename.rs"]
mod rename;

const SAMPLE: &str = "out/scene/sample.json";

fn write_scene(root: &Path, value: Value) {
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

fn open_scene(label: &str) -> (TestDir, Document, Value) {
    let root = TestDir::new(&format!("scene-{label}"));
    fs::create_dir_all(root.join("out/scene")).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root": &*root,"operation":"image_encode","dimensions":[4,4]}),
        &[255u8; 64][..],
    )
    .unwrap();
    fs::write(root.join("assets/ui/test.png"), png).unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    write_scene(&root, value.clone());
    let document = Document::open(&root, Editor::Scene, SAMPLE).unwrap();
    (root, document, value)
}

fn restored_draft(root: &Path) -> Value {
    let mut restored = Document::open(root, Editor::Scene, SAMPLE).unwrap();
    restored.restore_draft().unwrap();
    serde_json::from_str(&restored.text).unwrap()
}

#[test]
fn position_edit_survives_undo_redo_draft_restore_and_compact_save() {
    let (root, mut document, mut next) = open_scene("position");
    document.validate().unwrap();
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
    assert_eq!(
        restored_draft(&root),
        serde_json::from_str::<Value>(&document.text).unwrap()
    );
    document.save("20261218_130000").unwrap();
    let saved = fs::read(root.join(SAMPLE)).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&saved).unwrap()["assets"]["ui"]["image"]["test"]["px"],
        30.5
    );
    assert_eq!(
        saved,
        serde_json::to_vec(&tools_desktop::encode_wire_scene(&root, next.clone()).unwrap())
            .unwrap()
    );
    assert_eq!(document.text, serde_json::to_string_pretty(&next).unwrap());
    assert!(!document.dirty());
}

#[test]
fn attached_text_round_trips_and_rejects_invalid_font_size() {
    let (root, mut document, mut draft) = open_scene("label");
    draft["assets"]["ui"]["image"]["test"]["texts"] = json!([{"text":"Preview","offset_x":0,"offset_y":0,"font":"./assets/fonts/ui.ttf","font_size":24,"color":"#FFFFFFFF"}]);
    document.text = draft.to_string();
    document.save("20261218_130001").unwrap();
    assert_eq!(
        fs::read(root.join(SAMPLE)).unwrap(),
        serde_json::to_vec(&tools_desktop::encode_wire_scene(&root, draft.clone()).unwrap())
            .unwrap()
    );
    let mut invalid_text = draft.clone();
    invalid_text["assets"]["ui"]["image"]["test"]["texts"][0]["font_size"] = json!(0);
    document.text = invalid_text.to_string();
    assert!(document.validate().is_err());
    document.text = draft.to_string();
    document.save_draft().unwrap();
    assert_eq!(restored_draft(&root), draft);
}

#[test]
fn uv_drawing_and_preview_share_the_validated_pixel_rectangle() {
    let (root, mut document, mut next) = open_scene("uv");
    let image = &mut next["assets"]["ui"]["image"]["test"];
    image["uv"] = json!({"u0":0.125,"v0":0,"u1":0.625,"v1":1});
    let resolved =
        tools_desktop::scene::resolve_visual(&root, scene_logic::edit::Kind::Image, image, 0)
            .unwrap()
            .unwrap();
    assert_eq!(resolved.bounds.size, [2.0, 4.0]);
    assert_eq!(resolved.patches[0].uv.edges(), [0.0, 0.0, 0.5, 1.0]);
    assert_eq!(resolved.preview_pixels().unwrap().size, [2, 4]);
    next["assets"]["ui"]["image"]["test"]["uv"] = json!({"u0":0.01,"v0":0,"u1":0.02,"v1":1});
    document.text = serde_json::to_string(&next).unwrap();
    assert!(document.validate().is_err());
}
