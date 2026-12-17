use super::*;
pub(super) fn inspector(ui: &mut egui::Ui, record: &mut Value) -> bool {
    let mut changed = false;
    egui::Grid::new("scene-inspector").show(ui, |ui| {
        for key in ["px", "py", "sx", "sy", "rotate"] {
            if let Some(mut number) = record[key].as_f64() {
                ui.label(key);
                if ui.add(egui::DragValue::new(&mut number)).changed() {
                    record[key] = serde_json::json!(number);
                    changed = true;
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
    changed
}
