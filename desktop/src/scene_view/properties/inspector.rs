use crate::scene_view::{Value, egui, scene};
pub(in crate::scene_view) fn inspector(
    ui: &mut egui::Ui,
    record: &mut Value,
    image: bool,
    status: &mut String,
) -> bool {
    let mut changed = false;
    if let (Some(x), Some(y)) = (record["px"].as_f64(), record["py"].as_f64()) {
        let mut position = [x, y];
        ui.label("位置");
        let moved = ui
            .horizontal(|ui| {
                let x = crate::widgets::numeric_input::drag(ui, &mut position[0], |field| {
                    field.prefix("X ")
                })
                .changed();
                let y = crate::widgets::numeric_input::drag(ui, &mut position[1], |field| {
                    field.prefix("Y ")
                })
                .changed();
                x || y
            })
            .inner;
        if moved {
            match scene::move_asset(record, position) {
                Ok(()) => changed = true,
                Err(error) => *status = error,
            }
        }
    }
    if record.get("sx").is_some() || record.get("sy").is_some() {
        ui.label("拡大率");
        changed |= ui
            .horizontal(|ui| {
                let x = number(ui, record, "sx", "横 ");
                let y = number(ui, record, "sy", "縦 ");
                x || y
            })
            .inner;
    }
    if let Some(rotation) = record["rotate"].as_f64() {
        let mut degrees = rotation.to_degrees();
        if crate::widgets::numeric_input::drag(ui, &mut degrees, |field| {
            field.prefix("回転 ").suffix("°")
        })
        .changed()
        {
            record["rotate"] = serde_json::json!(degrees.to_radians());
            changed = true;
        }
    }
    for (object, title, rows) in [
        (
            "size",
            "サイズ",
            &[[("width", "幅 "), ("height", "高さ ")]][..],
        ),
        (
            "slice",
            "スライス",
            &[
                [("left", "左 "), ("right", "右 ")],
                [("top", "上 "), ("bottom", "下 ")],
            ][..],
        ),
    ] {
        if let Some(fields) = record.get_mut(object) {
            ui.label(title);
            for [left, right] in rows {
                changed |= ui
                    .horizontal(|ui| {
                        let a = number(ui, fields, left.0, left.1);
                        let b = number(ui, fields, right.0, right.1);
                        a || b
                    })
                    .inner;
            }
        }
    }
    if image {
        let mut enabled = record.get("isometric").is_some();
        if ui.checkbox(&mut enabled, "等角投影の配置").changed() {
            if enabled {
                let position = [
                    record["px"].as_f64().unwrap_or_default(),
                    record["py"].as_f64().unwrap_or_default(),
                ];
                match scene_logic::document::IsometricBinding::initialize(position)
                    .and_then(|binding| binding.write(record))
                {
                    Ok(()) => changed = true,
                    Err(error) => *status = format!("{error:?}"),
                }
            } else if let Some(fields) = record.as_object_mut() {
                fields.shift_remove("isometric");
                changed = true;
            }
        }
        if let Ok(Some(binding)) = scene_logic::document::IsometricBinding::parse(record) {
            let mut snap = binding.projection.snap();
            if ui.checkbox(&mut snap, "等角グリッドに吸着").changed() {
                match binding
                    .set_snap(snap)
                    .and_then(|binding| binding.write(record))
                {
                    Ok(()) => changed = true,
                    Err(error) => *status = format!("{error:?}"),
                }
            }
        }
    }
    changed
}

fn number(ui: &mut egui::Ui, record: &mut Value, key: &str, label: &str) -> bool {
    let Some(mut value) = record[key].as_f64() else {
        return false;
    };
    if crate::widgets::numeric_input::drag(ui, &mut value, |field| field.prefix(label)).changed() {
        record[key] = serde_json::json!(value);
        true
    } else {
        false
    }
}
