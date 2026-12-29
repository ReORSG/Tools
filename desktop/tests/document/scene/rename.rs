use super::*;

const REFERENCE: &str = "out/scene/reference.json";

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
    write_scene(root, referring);
    tools_desktop::scene_graph::initialize(root).unwrap();
}

fn read_graph(root: &Path) -> Value {
    let path = root.join("out/.development_tool_suite/scene_transition_graph.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn assert_renamed_references(root: &Path) {
    let updated: Value = serde_json::from_slice(&fs::read(root.join(REFERENCE)).unwrap()).unwrap();
    let ui = &updated["assets"]["ui"];
    let button = &ui["button"]["go"];
    let nested = &ui["toggle button"]["menu"]["events"][0]["asset"]["data"];
    assert_eq!(updated["overlays"], json!(["renamed"]));
    assert_eq!(button["events"][0]["scene"], "renamed");
    assert_eq!(nested["events"][0]["scene"], "renamed");
    assert_eq!(button["transition"]["routes"][0]["scene"], "renamed");
    assert_eq!(nested["transition"]["scene"], "renamed");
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
    let graph = read_graph(&root);
    assert_eq!(
        graph["nodes"]["reference"]["destinations"],
        json!(["sample"])
    );
    document.save("20261218_130001").unwrap();
    assert_eq!(document.file, "out/scene/renamed.json");
    assert!(!root.join(SAMPLE).exists());
    assert_renamed_references(&root);
    let graph = read_graph(&root);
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
    let graph = read_graph(&root);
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
}
