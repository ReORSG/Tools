use super::*;

fn ready(label: &str) -> (SceneHarness, egui::FullOutput) {
    let mut h = SceneHarness::open(label, sample(), "test.png");
    let output = h.frame(vec![]);
    assert!(h.status.is_empty(), "{}", h.status);
    (h, output)
}

fn toggle_bounds(h: &SceneHarness, output: &egui::FullOutput) -> [egui::Rect; 2] {
    control_bounds(h, output, &toggle_ref())
}

fn control_bounds(
    h: &SceneHarness,
    output: &egui::FullOutput,
    reference: &AssetRef,
) -> [egui::Rect; 2] {
    let texture = h.editor.visuals.assets[reference].texture.id();
    let mut bounds: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh)
                if mesh.texture_id == texture && mesh.calc_bounds().width() > 10.0 =>
            {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .collect();
    bounds.sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
    bounds.try_into().expect("one toggle per canvas")
}

#[test]
fn preview_cycle_wraps_and_a_cancelled_press_keeps_its_state() {
    let mut value = sample();
    let mut asset = value["assets"]["ui"]["toggle button"]
        .as_object_mut()
        .unwrap()
        .remove("switch")
        .unwrap();
    let fields = asset.as_object_mut().unwrap();
    let images = fields.remove("state").unwrap();
    fields.remove("default");
    fields.insert(
        "states".into(),
        json!([{"name":"first","image":images["off"]},{"name":"second","image":images["on"]}]),
    );
    value["assets"]["ui"]["cycle button"] = json!({"switch": asset});
    for reference in value["asset_order"].as_array_mut().unwrap() {
        if *reference == "ui.toggle button.switch" {
            *reference = json!("ui.cycle button.switch");
        }
    }
    let reference = AssetRef::parse("ui.cycle button.switch").unwrap();
    let mut h = SceneHarness::open("cycle", value, "test.png");
    let original = h.document.text.clone();
    let output = h.frame(vec![]);
    let point = control_bounds(&h, &output, &reference)[1].center();
    for expected in ["second", "first", "second"] {
        h.click(point);
        assert_eq!(h.editor.preview_cycles[reference.as_str()], expected);
        assert!(h.status.ends_with(expected));
    }
    h.pointer(point, egui::PointerButton::Primary, Some(true));
    h.pointer(
        egui::pos2(-10.0, -10.0),
        egui::PointerButton::Primary,
        Some(false),
    );
    assert_eq!(h.editor.preview_cycles[reference.as_str()], "second");
    assert_eq!(h.document.text, original);
    let mut broken: Value = serde_json::from_str(&original).unwrap();
    broken["assets"]["ui"]["cycle button"]["switch"]["states"][0]["image"]["file"] =
        json!("./assets/ui/missing.png");
    h.document.text = broken.to_string();
    h.frame(vec![]);
    h.click(point);
    assert_eq!(h.editor.preview_cycles[reference.as_str()], "second");
    assert!(!h.status.ends_with("first"));
}

fn selected(label: &str) -> SceneHarness {
    let (mut h, out) = ready(label);
    h.click(toggle_bounds(&h, &out)[0].center());
    assert_eq!(
        h.editor.editing.layers.selected.as_ref(),
        Some(&toggle_ref())
    );
    h
}

#[test]
fn scene_editor_uploads_texture_and_draws_shared_plan() {
    let (h, output) = ready("texture");
    let asset = h
        .editor
        .visuals
        .assets
        .get(&AssetRef::parse("ui.image.test").unwrap())
        .unwrap();
    let texture = asset.texture.id();
    let image_meshes = output.shapes.iter().filter(|shape| {
        matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == texture && mesh.indices.len() == 6)
    }).count();
    assert_eq!(
        image_meshes, 4,
        "edit canvas and live preview both draw the shared image"
    );

    assert!(!h.document.dirty());
    let toggle = AssetRef::parse("ui.toggle button.switch").unwrap();
    let toggle_texture = h.editor.visuals.assets[&toggle].texture.id();
    assert_eq!(
        texture, toggle_texture,
        "same source shares the GPU texture"
    );
    assert!(std::sync::Arc::ptr_eq(
        &asset.image.pixels.rgba,
        &h.editor.visuals.assets[&toggle].image.pixels.rgba
    ));
}

#[test]
fn preview_toggle_does_not_edit_document() {
    let (mut h, output) = ready("preview");
    let before = h.document.text.clone();
    h.click(toggle_bounds(&h, &output)[1].center());
    assert!(h.editor.preview_on.contains(toggle_ref().as_str()));
    assert_eq!(h.document.text, before);
}

#[test]
fn drag_tracks_pointer_outside_original_bounds_and_undoes_as_one_edit() {
    let (mut h, output) = ready("drag");
    let before = h.document.text.clone();
    let toggle = toggle_ref();
    let editing_bounds = toggle_bounds(&h, &output)[0];
    let start = editing_bounds.center();
    let scale = f64::from(editing_bounds.width()) / 80.0;
    let mut positions = Vec::new();
    for (dx, dy, button) in [
        (0.0, 0.0, Some(true)),
        (45.0, -12.0, None),
        (65.0, -24.0, None),
        (90.0, -30.0, Some(false)),
    ] {
        let point = start + egui::vec2(dx, dy);
        let previous = h.document.text.clone();
        h.pointer(point, egui::PointerButton::Primary, button);
        if let Some(previous) = h.editor.history_previous(previous) {
            h.document.remember(previous);
        }
        let current: Value = serde_json::from_str(&h.document.text).unwrap();
        let record = &current["assets"]["ui"]["toggle button"]["switch"];
        positions.push((
            record["px"].as_f64().unwrap(),
            record["py"].as_f64().unwrap(),
        ));
    }
    assert_eq!(
        h.editor.editing.layers.selected.as_ref(),
        Some(&toggle),
        "drag selects the asset at the press origin even if the first movement leaves it"
    );
    assert!(
        positions.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "{positions:?}"
    );
    let last = positions.last().unwrap();
    assert!(
        (last.0 - (200.0 + 90.0 / scale)).abs() <= 1.0,
        "{positions:?}"
    );
    assert!((last.1 - 30.0 / scale).abs() <= 1.0, "{positions:?}");
    h.document.undo();
    assert_eq!(h.document.text, before, "one undo restores the whole drag");
    assert!(!h.document.can_undo());
}

#[test]
fn native_copy_and_paste_shortcuts_use_the_selected_asset() {
    let mut h = selected("paste");
    let toggle = toggle_ref();
    // Native winit delivers Copy/Paste, rather than Key C/V, to egui.
    let output = h.frame(vec![egui::Event::Copy]);
    assert!(
        h.editor.editing.clipboard.is_some(),
        "native Ctrl+C captures the selected asset"
    );
    assert!(output.platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == toggle.as_str())
    ));
    let before = h.document.text.clone();
    h.frame(vec![egui::Event::Paste(toggle.as_str().to_owned())]);
    let pasted: Value = serde_json::from_str(&h.document.text).unwrap();
    assert!(
        pasted["assets"]["ui"]["toggle button"]
            .get("switch_2")
            .is_some(),
        "native Ctrl+V creates the copied asset"
    );
    h.document.remember(before.clone());
    h.document.undo();
    assert_eq!(h.document.text, before);
}

#[test]
fn consecutive_arrow_presses_move_selection_twice() {
    let mut h = selected("arrows");
    // Let egui apply the canvas focus change before the first key event.
    h.frame(vec![]);
    fn x(text: &str) -> f64 {
        serde_json::from_str::<Value>(text).unwrap()["assets"]["ui"]["toggle button"]["switch"]["px"].as_f64().unwrap()
    }
    let previous = h.document.text.clone();
    for pressed in [true, false, true, false] {
        h.key(egui::Key::ArrowRight, pressed);
    }
    assert_eq!(x(&h.document.text), x(&previous) + 2.0);
    h.document.remember(previous.clone());
    h.document.undo();
    assert_eq!(h.document.text, previous);
}

#[test]
fn right_click_switches_from_canvas_add_menu_to_toggle_actions() {
    let (mut h, initial) = ready("menu");
    let editing_bounds = toggle_bounds(&h, &initial)[0];
    let toggle = toggle_ref();
    let empty = editing_bounds.center() + egui::vec2(-80.0, 35.0);
    let shows_add_menu = |output: &egui::FullOutput| {
        output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("素材を追加")))
    };
    let mut menu_visible = false;
    for pressed in [true, false] {
        let output = h.pointer(empty, egui::PointerButton::Secondary, Some(pressed));
        menu_visible |= shows_add_menu(&output);
    }
    let output = h.frame(vec![]);
    menu_visible |= shows_add_menu(&output);
    assert!(
        h.editor.editing.create_position.is_some(),
        "right click records the placement point"
    );
    assert!(menu_visible, "right click on the canvas opens the add menu");
    let layer_point = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "トグル  switch" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap();
    h.key(egui::Key::Escape, true);
    for pressed in [true, false] {
        h.pointer(layer_point, egui::PointerButton::Secondary, Some(pressed));
    }
    let layer_output = h.frame(vec![]);
    assert_eq!(h.editor.editing.layers.selected.as_ref(), Some(&toggle));
    for label in [
        "素材・見た目",
        "排他トグル設定",
        "情報をコピー",
        "レイヤー・配置",
        "動作・遷移",
    ] {
        assert!(layer_output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text() == label)), "layer menu missing {label}");
    }
}
