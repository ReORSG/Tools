use super::super::commands::clipboard::Clipboard;
use super::*;

#[test]
fn paste_offsets_and_selects_a_copy_without_changing_the_source() {
    let source = SceneDocument::from_resolved_value(sample(), None).unwrap();
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.image.test").unwrap()]);
    let mut clipboard = Clipboard::capture(&source, &roots).unwrap();
    let (pasted, selected) = clipboard.paste(&source).unwrap();
    assert!(selected.contains(&AssetRef::parse("ui.image.test_2").unwrap()));
    assert_eq!(pasted.assets.ui.image["test_2"]["px"], 32.0);
    assert_eq!(pasted.assets.ui.image["test_2"]["py"], -32.0);
    assert_eq!(source.assets.ui.image.len(), 1);
}

#[test]
fn same_scene_paste_keeps_copy_adjacent_before_embedded_layers() {
    let source = SceneDocument::from_resolved_value(sample(), None).unwrap();
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.image.test").unwrap()]);
    let mut layered = source.clone();
    layered
        .assets
        .ui
        .image
        .insert("front".into(), source.assets.ui.image["test"].clone());
    layered.asset_order.push("ui.image.front".into());
    layered.assets.ui.toggle.get_mut("switch").unwrap()["events"] = json!([{
        "type":"show",
        "asset":{"group":"image","name":"child","layer":1,"critical":false,"prefetch":false,
            "data":source.assets.ui.image["test"]}
    }]);
    let mut clipboard = Clipboard::capture(&layered, &roots).unwrap();
    let (adjacent, _) = clipboard.paste(&layered).unwrap();
    assert_eq!(
        adjacent
            .layout()
            .unwrap()
            .layers
            .iter()
            .map(AssetRef::as_str)
            .collect::<Vec<_>>(),
        [
            "ui.image.test",
            "ui.image.test_2",
            "ui.image.child",
            "ui.toggle button.switch",
            "ui.image.front"
        ]
    );
}

#[test]
fn cross_scene_paste_imports_only_required_overlays_and_rejects_self_reference() {
    let source = SceneDocument::from_resolved_value(sample(), None).unwrap();
    let mut overlay_source = source.clone();
    overlay_source.overlays = vec!["picker".into(), "unused".into()];
    overlay_source.assets.ui.button.insert(
        "open".into(),
        json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0,
            "state":{"idle":{"file":"./assets/ui/test.png"},"on push":{"file":"./assets/ui/test.png"}},
            "events":[{"type":"open_overlay","scene":"picker"}]}),
    );
    overlay_source.asset_order.push("ui.button.open".into());
    let roots = std::collections::BTreeSet::from([AssetRef::parse("ui.button.open").unwrap()]);
    let mut clipboard = Clipboard::capture(&overlay_source, &roots).unwrap();
    let mut destination = source.clone();
    destination.scene = "other".into();
    destination.overlays = vec!["existing".into()];
    let (pasted, _) = clipboard.paste(&destination).unwrap();
    assert_eq!(pasted.overlays, ["existing", "picker"]);
    pasted.validate_formal_fields().unwrap();
    let (pasted_again, _) = clipboard.paste(&pasted).unwrap();
    assert_eq!(pasted_again.overlays, pasted.overlays);
    destination.scene = "picker".into();
    assert!(clipboard.paste(&destination).is_err());
}
