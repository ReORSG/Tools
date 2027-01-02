use super::*;
use std::fs;
#[test]
fn retired_scene_version_is_rejected_without_rewriting_the_file() {
    let root = std::env::temp_dir().join(format!("tools-retired-scene-{}", std::process::id()));
    fs::create_dir_all(root.join("out/scene")).unwrap();
    fs::create_dir_all(root.join("assets/.scene_generated")).unwrap();
    let file = "out/scene/sample.json";
    for version in [1, 3] {
        let raw = serde_json::json!({"version":version,"scene":"sample","assets":{}}).to_string();
        fs::write(root.join(file), &raw).unwrap();
        assert!(Document::open(&root, Editor::Scene, file).is_err());
        assert_eq!(fs::read_to_string(root.join(file)).unwrap(), raw);
    }
    let current = Document::new_document(&root, Editor::Scene, "current").unwrap();
    fs::write(root.join(&current.file), &current.text).unwrap();
    assert!(Document::open(&root, Editor::Scene, &current.file).is_ok());
    fs::write(root.join("assets/.scene_generated/old.png"), b"old").unwrap();
    fs::write(root.join("assets/current.png"), b"current").unwrap();
    assert_eq!(
        tools_desktop::dictionary::preview(&root).unwrap().summary["files"],
        1
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn fixed_documents_open_without_entering_a_path() {
    let root = std::env::temp_dir().join(format!("tools-fixed-documents-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = workspace::prepare(&root).unwrap();
    let formation = Document::open_or_new_fixed(&root, Editor::Formation, "").unwrap();
    assert_eq!(formation.file, "out/data/formation/formation.csv");
    assert_eq!(
        tools_core::formation::editor_import_draft(&formation.text)
            .unwrap()
            .len(),
        1
    );
    assert!(formation.dirty());
    assert_eq!(
        Document::open_or_new_fixed(&root, Editor::Gacha, "rare")
            .unwrap()
            .file,
        "assets/gacha/gacha_rare_0.json"
    );
    assert_eq!(
        Document::open_or_new_fixed(&root, Editor::QuestRoutes, "")
            .unwrap()
            .file,
        tools_desktop::other_documents::ROUTES
    );
    let existing = root.join("out/data/quest");
    fs::create_dir_all(&existing).unwrap();
    fs::write(existing.join("quest_routes.json"), "{}").unwrap();
    assert!(
        !Document::open_or_new_fixed(&root, Editor::QuestRoutes, "")
            .unwrap()
            .dirty()
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn native_editor_panels_render_without_mutating_open_documents() {
    let root =
        std::env::temp_dir().join(format!("tools-native-editor-panels-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for editor in Editor::ALL {
        let mut app = App::new();
        app.root = Some(root.clone());
        app.editor = editor;
        app.document = match editor {
            Editor::Scene
            | Editor::Quest
            | Editor::Gacha
            | Editor::QuestRoutes
            | Editor::Motion => Some(
                Document::new_document(
                    &root,
                    editor,
                    match editor {
                        Editor::Quest => "1",
                        Editor::Gacha => "normal",
                        _ => "sample",
                    },
                )
                .unwrap(),
            ),
            Editor::Formation => {
                let text = format!(
                    "{}\n1,Formation,,1,NONE,,,,,,,,\n",
                    tools_core::formation::HEADERS.join(",")
                );
                Some(
                    Document::create(&root, editor, "out/data/formation/formation.csv", text)
                        .unwrap(),
                )
            }
            Editor::Atlas | Editor::Dictionary | Editor::ForbiddenWords => None,
            _ => {
                let kind = tools_desktop::master::name(editor).unwrap();
                let file = tools_core::tool_catalog::default_master_path(kind).unwrap();
                let text = tools_core::csv::encode(
                    tools_desktop::master::columns(editor).unwrap(),
                    &[],
                    false,
                    false,
                    tools_core::csv::MAX_BYTES,
                )
                .unwrap();
                Some(Document::create(&root, editor, &file, text).unwrap())
            }
        };
        app.refresh();
        if editor == Editor::Quest {
            app.files_visible = false;
            app.generator_open = true;
        }
        let previous = app.document.as_ref().map(|document| document.text.clone());
        let context = egui::Context::default();
        let output = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 640.0),
                )),
                ..Default::default()
            },
            |ctx| {
                app.menu(ctx);
                app.files_panel(ctx);
                app.quest_windows(ctx);
                app.document_panel(ctx);
            },
        );
        assert!(
            !output.shapes.is_empty(),
            "{} rendered no widgets",
            editor.label()
        );
        assert_eq!(
            app.document.as_ref().map(|document| document.text.clone()),
            previous,
            "{} changed document without input",
            editor.label()
        );
        assert!(app.status.is_empty(), "{}: {}", editor.label(), app.status);
    }
    fs::remove_dir_all(root).unwrap();
}
