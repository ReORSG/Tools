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
