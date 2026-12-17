use super::*;
pub(super) fn inspector(
    ui: &mut egui::Ui,
    record: &mut Value,
    image: bool,
    status: &mut String,
) -> bool {
    let mut changed = false;
    egui::Grid::new("scene-inspector").show(ui, |ui| {
        for key in ["px", "py", "sx", "sy", "rotate"] {
            if let Some(mut number) = record[key].as_f64() {
                ui.label(key);
                if ui.add(egui::DragValue::new(&mut number)).changed() {
                    if matches!(key, "px" | "py") {
                        let position = [
                            if key == "px" {
                                number
                            } else {
                                record["px"].as_f64().unwrap_or_default()
                            },
                            if key == "py" {
                                number
                            } else {
                                record["py"].as_f64().unwrap_or_default()
                            },
                        ];
                        match scene::move_asset(record, position) {
                            Ok(()) => changed = true,
                            Err(error) => *status = error,
                        }
                    } else {
                        record[key] = serde_json::json!(number);
                        changed = true;
                    }
                }
                ui.end_row();
            }
        }
        if let Some(file) = record
            .get_mut("file")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
        {
            let mut file = file;
            ui.label("file");
            if ui.text_edit_singleline(&mut file).changed() {
                record["file"] = serde_json::json!(file);
                changed = true;
            }
            ui.end_row();
        }
        for (object, keys) in [
            ("uv", &["u0", "v0", "u1", "v1"][..]),
            ("slice", &["left", "right", "top", "bottom"][..]),
            ("size", &["width", "height"][..]),
        ] {
            for key in keys {
                if let Some(mut number) = record[object][*key].as_f64() {
                    ui.label(format!("{object}.{key}"));
                    if ui.add(egui::DragValue::new(&mut number)).changed() {
                        record[object][*key] = serde_json::json!(number);
                        changed = true;
                    }
                    ui.end_row();
                }
            }
        }
    });
    if image {
        let mut enabled = record.get("isometric").is_some();
        if ui.checkbox(&mut enabled, "Isometric placement").changed() {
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
            if ui.checkbox(&mut snap, "Snap to isometric grid").changed() {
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
