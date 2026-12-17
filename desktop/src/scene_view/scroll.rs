use super::*;
pub(super) fn update_scroll(
    ui: &egui::Ui,
    response: &egui::Response,
    view: Viewport,
    value: &Value,
    prepared: &scene_logic::document::PreparedDocument<'_>,
    assets: &BTreeMap<AssetRef, FrameAsset<'_>>,
    positions: &mut BTreeMap<String, scene_logic::scroll::ScrollPosition>,
) {
    use scene_logic::{
        drawing::ContentBounds,
        scroll::{last_scroll_target, wheel_delta},
    };
    let Some(point) = response.hover_pos() else {
        return;
    };
    let Some(groups) = value["scroll_groups"].as_object() else {
        return;
    };
    let local = point - response.rect.min;
    let Some(name) = last_scroll_target(
        view,
        [f64::from(local.x), f64::from(local.y)],
        groups.keys().filter_map(|name| {
            if prepared.initial_groups.get(name) == Some(&true) {
                prepared
                    .scroll_groups
                    .get(name.as_str())
                    .map(|group| (name, group.viewport))
            } else {
                None
            }
        }),
    ) else {
        return;
    };
    let group = &prepared.scroll_groups[name.as_str()];
    let mut bounds = ContentBounds::default();
    for member in &group.members {
        if let Some(reference) = AssetRef::parse(member)
            && let (Some(asset), Some(matrix)) =
                (assets.get(&reference), prepared.matrices.get(&reference))
            && bounds
                .include_transformed(asset.local_bounds, *matrix)
                .is_err()
        {
            return;
        }
    }
    let Ok(content) = bounds.rect() else {
        return;
    };
    let mut position = positions
        .get(name)
        .copied()
        .unwrap_or_else(|| group.viewport.position([0.0; 2]).unwrap());
    let record = &groups[name];
    let axes = [record["scroll_x"] == true, record["scroll_y"] == true];
    ui.input(|input| {
        for event in &input.events {
            if let egui::Event::MouseWheel {
                unit,
                delta,
                modifiers,
            } = event
            {
                let mode = match unit {
                    egui::MouseWheelUnit::Point => 0,
                    egui::MouseWheelUnit::Line => 1,
                    egui::MouseWheelUnit::Page => 2,
                };
                if let Some(delta) = wheel_delta(
                    axes,
                    [-f64::from(delta.x), -f64::from(delta.y)],
                    mode,
                    modifiers.shift,
                ) && let Some(next) = group.viewport.move_offset(position, delta, content)
                {
                    position = next;
                }
            }
        }
    });
    positions.insert(name.clone(), position);
}
