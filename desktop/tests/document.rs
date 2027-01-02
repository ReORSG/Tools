#[path = "document/assets.rs"]
mod assets;
#[path = "document/publication.rs"]
mod publication;
#[path = "document/scene.rs"]
mod scene;
mod support;

use std::fs;
use support::TestDir;
use tools_desktop::{Document, Editor};

#[test]
fn editor_save_validates_and_preserves_external_changes() {
    let root = TestDir::new("document");
    let folder = root.join("out/data/formation");
    fs::create_dir_all(&folder).unwrap();
    let file = "out/data/formation/formation.csv";
    let original = format!(
        "{}\n1,Initial★10,,1,NONE,,,,,,,,\n",
        tools_core::formation::HEADERS.join(",")
    );
    fs::write(root.join(file), &original).unwrap();
    assert_eq!(Editor::Formation.files(&root).unwrap(), vec![file]);
    let mut document = Document::open(&root, Editor::Formation, file).unwrap();
    assert!(!document.dirty());
    document.text = original.replace("★10", "★");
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
}

#[test]
fn offline_item_save_writes_the_encoded_master() {
    use tools_desktop::master;
    let root = TestDir::new("master");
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
}

#[test]
fn gacha_save_checks_character_master_revision() {
    use serde_json::json;
    let root = TestDir::new("gacha");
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
}
