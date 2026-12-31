use super::support::TestDir;
use std::{collections::BTreeMap, fs, io::Read, path::Path};
use tools_core::public_data::Options;

struct Publication {
    root: TestDir,
    baseline: serde_json::Value,
    sources: BTreeMap<String, Vec<u8>>,
    options: Options,
}

fn publication(label: &str) -> Publication {
    let root = TestDir::new(&format!("publication-{label}"));
    let baseline: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../rust_core/tests/fixtures/phase2b_baseline.json"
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
    Publication {
        root,
        baseline,
        sources,
        options,
    }
}

#[test]
fn native_publication_preserves_sources_and_verifies_zip() {
    let Publication {
        root,
        baseline,
        sources,
        options,
    } = publication("zip");
    let destination = root.join("public.zip");
    let count = tools_desktop::publication::export(&root, &destination, &options).unwrap();
    let original_zip = fs::read(&destination).unwrap();
    assert_archive_contents(&original_zip, count, &baseline);
    for (name, bytes) in sources {
        assert_eq!(fs::read(root.join(name)).unwrap(), bytes);
    }
    assert!(!root.join("out/dict").exists());
    assert!(tools_desktop::publication::export(&root, &destination, &options).is_err());
    assert_eq!(fs::read(&destination).unwrap(), original_zip);
}

fn assert_archive_contents(bytes: &[u8], count: usize, baseline: &serde_json::Value) {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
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
}

fn write_quest_selector(root: &Path) {
    fs::create_dir_all(root.join("out/scene/quest")).unwrap();
    fs::write(
        root.join("out/scene/quest/quest_select.json"),
        br#"{"version":2,"scene":"quest/quest_select","assets":{"ui":{"button":{"start":{}},"toggle button":{"tab":{"events":[{"type":"show","asset":{"group":"button","name":"weekly","data":{}}}]}}}},"scroll_groups":{"weekly_list":{"members":["ui.button.weekly"]}}}"#,
    )
    .unwrap();
}

#[test]
fn route_candidates_include_buttons_embedded_in_scroll_groups() {
    let root = TestDir::new("route-candidates");
    write_quest_selector(&root);
    let candidates = tools_desktop::other_documents::route_candidates(&root).unwrap();
    assert_eq!(candidates["weekly"], ["weekly_list"]);
    assert!(candidates["start"].is_empty());
}

fn write_story_pages(root: &Path) {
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
    fs::write(story_directory.join("AdvPlayPage11101-3.html"), b"").unwrap();
}

#[test]
fn story_routes_require_a_mapping_and_invalid_routes_leave_no_archive() {
    let Publication { root, options, .. } = publication("routes");
    let routes = root.join("out/data/quest/quest_routes.json");
    fs::create_dir_all(routes.parent().unwrap()).unwrap();
    write_quest_selector(&root);
    fs::write(&routes, br#"{"start":1}"#).unwrap();
    let planned = tools_desktop::publication::plan(&root, &options).unwrap();
    assert_eq!(
        planned.outputs["data/quest/quest_routes.json"],
        br#"{"start":1}"#
    );
    write_story_pages(&root);
    let page = tools_core::quest_routes::STORY_PAGES[0];
    let html =
        fs::read_to_string(root.join("assets/memorial/page/episode").join(page.file)).unwrap();
    for invalid in [
        html.replace(" href=", " data-href="),
        html.replace("<a href=", "<div href=")
            .replace("</a>", "</div>"),
        html.replace("<a href=", "<!-- <a href=")
            .replace("</a>", "</a> -->"),
        html.replace("Example episode", "<b>Example episode</b>"),
    ] {
        assert!(tools_core::quest_routes::parse_story_page(page, &invalid).is_err());
    }
    let escaped = html.replace("11101&storyIndex", "11101&amp;storyIndex");
    let catalogue = tools_core::quest_routes::parse_story_page(page, &escaped).unwrap();
    assert_eq!(catalogue[0].title, "Example chapter");
    assert_eq!(catalogue[0].episodes[0].title, "Example episode");
    assert_eq!(
        tools_desktop::other_documents::story_ids(&root).unwrap(),
        [1110101, 1110103].into()
    );
    fs::copy(
        root.join("out/quest/1.json"),
        root.join("out/quest/1110101.json"),
    )
    .unwrap();
    assert!(tools_desktop::publication::plan(&root, &options).is_err());
    fs::write(&routes, br#"{"start":1,"story/1110102":1110102}"#).unwrap();
    assert!(tools_desktop::publication::plan(&root, &options).is_err());
    fs::write(&routes, br#"{"start":1,"story/1110101":1110101}"#).unwrap();
    let planned = tools_desktop::publication::plan(&root, &options).unwrap();
    assert_eq!(
        planned.outputs["data/quest/quest_routes.json"],
        br#"{"start":1,"story/1110101":1110101}"#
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
}
