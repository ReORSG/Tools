use super::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const SAMPLE: &str = "out/scene/sample.json";
const REFERENCE: &str = "out/scene/reference.json";

fn open_scene(label: &str) -> (PathBuf, Document, Value) {
    let root = std::env::temp_dir().join(format!(
        "tools-desktop-scene-{label}-{}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("out/scene")).unwrap();
    fs::create_dir_all(root.join("assets/ui")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        &[255u8; 64][..],
    )
    .unwrap();
    fs::write(root.join("assets/ui/test.png"), png).unwrap();
    let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"test":{"file":"./assets/ui/test.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}}},"button":{},"toggle button":{},"window":{}}},"asset_order":["ui.image.test"],"critical":[],"prefetch":[]});
    fs::write(
        root.join(SAMPLE),
        tools_desktop::encode_wire_scene(&root, value.clone())
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let document = Document::open(&root, Editor::Scene, SAMPLE).unwrap();
    (root, document, value)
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
    let mut restored = Document::open(&root, Editor::Scene, SAMPLE).unwrap();
    restored.restore_draft().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&restored.text).unwrap(),
        serde_json::from_str::<serde_json::Value>(&document.text).unwrap()
    );
    document.save("20261218_130000").unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(root.join(SAMPLE)).unwrap())
            .unwrap()["assets"]["ui"]["image"]["test"]["px"],
        30.5
    );
    let before = fs::read(root.join(SAMPLE)).unwrap();
    assert_eq!(
        before,
        serde_json::to_vec(&tools_desktop::encode_wire_scene(&root, next.clone()).unwrap())
            .unwrap()
    );
    assert_eq!(document.text, serde_json::to_string_pretty(&next).unwrap());
    assert!(!document.dirty());
    fs::remove_dir_all(root).unwrap();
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
    let mut restored = Document::open(&root, Editor::Scene, SAMPLE).unwrap();
    restored.restore_draft().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&restored.text).unwrap(),
        draft
    );
    fs::remove_dir_all(root).unwrap();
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
    fs::remove_dir_all(root).unwrap();
}

fn write_referring_scene(root: &Path, mut referring: Value) {
    referring["scene"] = json!("reference");
    referring["overlays"] = json!(["sample"]);
    let state = json!({"file":"./assets/ui/test.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
    referring["assets"]["ui"]["button"]["go"] = json!({
        "px":0,"py":0,"sx":1,"sy":1,"rotate":0,
        "state":{"idle":state,"on push":state},
        "events":[{"type":"open_overlay","scene":"sample"}],
        "transition":{"mode":"conditional","routes":[{"condition":"ready","scene":"sample"}]}
    });
    referring["assets"]["ui"]["toggle button"]["menu"] = json!({
        "px":0,"py":0,"sx":1,"sy":1,"rotate":0,
        "default":"off","state":{"off":state,"on":state},
        "events":[{"type":"show","asset":{"group":"button","name":"nested","layer":3,
            "critical":false,"prefetch":false,"data":{
                "px":0,"py":0,"sx":1,"sy":1,"rotate":0,
                "state":{"idle":state,"on push":state},
                "events":[{"type":"open_overlay","scene":"sample"}],
                "transition":{"mode":"normal","scene":"sample"}
            }}}]
    });
    referring["asset_order"]
        .as_array_mut()
        .unwrap()
        .push(json!("ui.button.go"));
    referring["asset_order"]
        .as_array_mut()
        .unwrap()
        .push(json!("ui.toggle button.menu"));
    fs::write(
        root.join(REFERENCE),
        serde_json::to_vec(&tools_desktop::encode_wire_scene(root, referring).unwrap()).unwrap(),
    )
    .unwrap();
    tools_desktop::scene_graph::initialize(root).unwrap();
}

#[test]
fn rename_and_relocation_update_references_graph_and_export_paths() {
    let (root, mut document, draft) = open_scene("rename");
    let mut renamed = draft.clone();
    renamed["scene"] = json!("renamed");
    document.text = serde_json::to_string(&renamed).unwrap();
    fs::write(root.join("out/scene/renamed.json"), "occupied").unwrap();
    assert!(document.save("20261218_130001").is_err());
    assert!(root.join(SAMPLE).is_file());
    fs::remove_file(root.join("out/scene/renamed.json")).unwrap();
    write_referring_scene(&root, draft);
    let graph_path = root.join("out/.development_tool_suite/scene_transition_graph.json");
    let graph: serde_json::Value = serde_json::from_slice(&fs::read(&graph_path).unwrap()).unwrap();
    assert_eq!(
        graph["nodes"]["reference"]["destinations"],
        json!(["sample"])
    );
    document.save("20261218_130001").unwrap();
    assert_eq!(document.file, "out/scene/renamed.json");
    assert!(!root.join(SAMPLE).exists());
    let updated: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(REFERENCE)).unwrap()).unwrap();
    assert_eq!(updated["overlays"], json!(["renamed"]));
    assert_eq!(
        updated["assets"]["ui"]["button"]["go"]["events"][0]["scene"],
        "renamed"
    );
    assert_eq!(
        updated["assets"]["ui"]["toggle button"]["menu"]["events"][0]["asset"]["data"]["events"][0]
            ["scene"],
        "renamed"
    );
    assert_eq!(
        updated["assets"]["ui"]["button"]["go"]["transition"]["routes"][0]["scene"],
        "renamed"
    );
    assert_eq!(
        updated["assets"]["ui"]["toggle button"]["menu"]["events"][0]["asset"]["data"]["transition"]
            ["scene"],
        "renamed"
    );
    let graph: serde_json::Value = serde_json::from_slice(&fs::read(&graph_path).unwrap()).unwrap();
    assert_eq!(
        graph["nodes"]["reference"]["destinations"],
        json!(["renamed"])
    );
    assert!(
        root.join("out/scene/sample.json.20261218_130001.00.bak")
            .exists()
    );
    document
        .relocate_scene("battle/guild", "renamed", "20261218_130002")
        .unwrap();
    assert_eq!(document.file, "out/scene/battle/guild/renamed.json");
    assert_eq!(
        tools_desktop::scene_catalog::resolve(&root, "battle/guild/renamed").unwrap(),
        document.file
    );
    let graph: serde_json::Value = serde_json::from_slice(&fs::read(&graph_path).unwrap()).unwrap();
    assert_eq!(
        graph["nodes"]["battle/guild/renamed"]["path"],
        document.file
    );
    assert_eq!(
        graph["nodes"]["reference"]["destinations"],
        json!(["battle/guild/renamed"])
    );
    let destination = root.join("scenes.zip");
    assert_eq!(
        tools_desktop::publication::export_scenes(&root, &destination).unwrap(),
        2
    );
    let archive = zip::ZipArchive::new(fs::File::open(destination).unwrap()).unwrap();
    assert_eq!(
        archive.file_names().collect::<Vec<_>>(),
        ["scene/battle/guild/renamed.json", "scene/reference.json"]
    );
    drop(archive);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn interrupted_rename_restores_both_scenes_and_removes_partial_output() {
    let (root, mut document, draft) = open_scene("recovery");
    write_referring_scene(&root, draft);
    document
        .relocate_scene("battle/guild", "renamed", "20261218_130002")
        .unwrap();
    // Simulate a stop after the destination and referring Scene were written,
    // before the previous Scene path could be removed.
    let source_bytes = fs::read(root.join(&document.file)).unwrap();
    let reference_bytes = fs::read(root.join(REFERENCE)).unwrap();
    let mut interrupted: serde_json::Value = serde_json::from_slice(&source_bytes).unwrap();
    interrupted["scene"] = json!("interrupted");
    let interrupted_bytes = serde_json::to_vec(&interrupted).unwrap();
    let mut interrupted_ref: serde_json::Value = serde_json::from_slice(&reference_bytes).unwrap();
    interrupted_ref["overlays"] = json!(["interrupted"]);
    let interrupted_ref_bytes = serde_json::to_vec(&interrupted_ref).unwrap();
    let target = "out/scene/interrupted.json";
    let source_backup = format!("{}.20261218_130003.00.bak", document.file);
    let reference_backup = format!("{REFERENCE}.20261218_130003.00.bak");
    fs::write(root.join(&source_backup), &source_bytes).unwrap();
    fs::write(root.join(&reference_backup), &reference_bytes).unwrap();
    fs::write(root.join(target), &interrupted_bytes).unwrap();
    fs::write(root.join(REFERENCE), &interrupted_ref_bytes).unwrap();
    let journal = root.join("out/.development_tool_suite/scene_rename_pending.json");
    let digest = tools_platform::read::digest;
    fs::write(&journal, serde_json::to_vec(&json!({"version":1,"changes":[
        {"path":target,"before":null,"after":digest(&interrupted_bytes),"backup":null},
        {"path":REFERENCE,"before":digest(&reference_bytes),"after":digest(&interrupted_ref_bytes),"backup":reference_backup},
        {"path":document.file,"before":digest(&source_bytes),"after":null,"backup":source_backup}
    ]})).unwrap()).unwrap();
    tools_desktop::scene_graph::initialize(&root).unwrap();
    assert!(!journal.exists());
    assert!(!root.join(target).exists());
    assert_eq!(fs::read(root.join(REFERENCE)).unwrap(), reference_bytes);
    assert_eq!(fs::read(root.join(&document.file)).unwrap(), source_bytes);
    fs::remove_dir_all(root).unwrap();
}
