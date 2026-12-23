#[path = "../../../../rust/preview/canvas/editor_nudge.rs"]
mod editor_nudge;
use crate::scene_view::{AssetRef, Value, egui, scene};
use scene_logic::{document::IsometricBinding, layout::SceneLayout};
use serde_json::json;

// eframe translates the native clipboard key presses into Copy/Paste events
// before forwarding input to egui. Keep key events as a fallback.
pub(in crate::scene_view) fn clipboard_events(ui: &egui::Ui) -> (bool, bool) {
    ui.input_mut(|input| {
        let mut copy = input.consume_key(egui::Modifiers::COMMAND, egui::Key::C);
        let mut paste = input.consume_key(egui::Modifiers::COMMAND, egui::Key::V);
        input.events.retain(|event| match event {
            egui::Event::Copy => {
                copy = true;
                false
            }
            egui::Event::Paste(_) => {
                paste = true;
                false
            }
            _ => true,
        });
        (copy, paste)
    })
}

pub(in crate::scene_view) fn lock_arrow_focus(ctx: &egui::Context, id: egui::Id) {
    ctx.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        )
    });
}

pub(in crate::scene_view) fn nudge(
    ui: &egui::Ui,
    value: &Value,
    layout: &SceneLayout<'_, Value>,
    roots: &std::collections::BTreeSet<AssetRef>,
    selected: Option<&AssetRef>,
    visible: &std::collections::BTreeSet<String>,
    locked: &std::collections::BTreeSet<AssetRef>,
) -> Option<(egui::Key, bool, Result<Value, String>)> {
    let modifiers = ui.input(|i| i.modifiers);
    if modifiers.command || modifiers.alt {
        return None;
    }
    let (key, repeat, direction) = [
        (egui::Key::ArrowLeft, [-1.0, 0.0]),
        (egui::Key::ArrowRight, [1.0, 0.0]),
        (egui::Key::ArrowUp, [0.0, 1.0]),
        (egui::Key::ArrowDown, [0.0, -1.0]),
    ]
    .into_iter()
    .find_map(|(key, direction)| {
        ui.input_mut(|i| {
            let repeat = i.events.iter().any(|event| matches!(event, egui::Event::Key {key: event_key, pressed: true, repeat: true, ..} if *event_key == key));
            i.consume_key(modifiers, key).then_some((key, repeat, direction))
        })
    })?;
    let references: Vec<_> = if roots.is_empty() {
        selected.into_iter().collect()
    } else {
        roots.iter().collect()
    };
    let references: Vec<_> = references
        .into_iter()
        .filter(|reference| visible.contains(reference.as_str()) && !locked.contains(*reference))
        .collect();
    if references.is_empty() {
        return None;
    }
    Some((
        key,
        repeat,
        move_assets(value, layout, &references, direction, modifiers.shift),
    ))
}

pub(in crate::scene_view) fn move_assets(
    value: &Value,
    layout: &SceneLayout<'_, Value>,
    references: &[&AssetRef],
    direction: [f64; 2],
    large: bool,
) -> Result<Value, String> {
    let mut next = value.clone();
    let mut rows = Vec::new();
    for reference in references {
        let record = scene::record(&mut next, reference, layout).ok_or("Missing selected asset")?;
        let iso = IsometricBinding::parse(record)
            .map_err(|e| format!("{e:?}"))?
            .map(|binding| {
                let [x, y, z] = binding.projection.grid();
                let [w, h] = binding.projection.tile();
                json!([x, y, z, w, h, binding.projection.snap()])
            });
        rows.push(json!({"px":record["px"],"py":record["py"],"iso":iso}));
    }
    let updates = editor_nudge::nudge(&json!({"rows":rows}), direction[0], direction[1], large)
        .ok_or("選択要素をこの方向へ移動できません。")?;
    for (reference, update) in references.iter().zip(updates) {
        let record = scene::record(&mut next, reference, layout).ok_or("Missing selected asset")?;
        let position = [
            update[0][0].as_f64().ok_or("Invalid position")?,
            update[0][1].as_f64().ok_or("Invalid position")?,
        ];
        scene::move_asset(record, position)?;
    }
    Ok(next)
}
