use crate::scene_view::{
    Document, Draft, SceneDocument, SceneEditor, Value,
    commands::{conversion, groups},
    egui,
    properties::{effect_editor, inspector},
    scene,
};
use scene_logic::document::PreparedDocument;

impl SceneEditor {
    pub(in crate::scene_view) fn details(
        &mut self,
        right: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
        scene: &SceneDocument,
        prepared: &PreparedDocument<'_>,
        draft: Draft,
    ) {
        let Draft {
            mut value,
            mut changed,
        } = draft;
        if self.editing.effect_editor.as_ref().is_some_and(|editor| {
            self.editing.layers.selected.as_ref() != Some(&editor.owner)
                || self.editing.layers.locked.contains(&editor.owner)
                || !prepared.layout.nodes.contains_key(&editor.owner)
        }) {
            self.editing.effect_editor = None;
        }
        self.embedded_preview(right, document, status);
        right.separator();
        right.strong("詳細設定");
        egui::ScrollArea::vertical()
            .id_salt("scene-inspector")
            .show(right, |ui| {
                if let Some(reference) = self.editing.layers.selected.clone() {
                    ui.label(egui::RichText::new(reference.as_str()).strong());
                    if self.editing.layers.locked.contains(&reference) {
                        ui.label("ロック中（レイヤー一覧で解除）");
                        return;
                    }
                    if !changed
                        && effect_editor::supported(reference.parts().0)
                        && let Some(record) =
                            scene::record(value.to_mut(), &reference, &prepared.layout)
                    {
                        changed = effect_editor::show(
                            ui,
                            document.root(),
                            scene,
                            &reference,
                            record,
                            &mut self.editing.effect_editor,
                        );
                        if changed {
                            return;
                        }
                    }
                    if !changed
                        && let Some(result) = groups::layer_controls(ui, scene, &value, &reference)
                    {
                        match result {
                            Ok(next) => {
                                value = std::borrow::Cow::Owned(next);
                                changed = true;
                            }
                            Err(error) => *status = error,
                        }
                    }
                    if !changed
                        && let Some((next, selected)) =
                            conversion::show(ui, document.root(), scene, &reference, &value, status)
                    {
                        value = std::borrow::Cow::Owned(next);
                        self.editing.layers.selected_roots =
                            std::collections::BTreeSet::from([selected.clone()]);
                        self.editing.layers.selected = Some(selected);
                        changed = true;
                        return;
                    }
                    if !changed
                        && let Some(next) = self.editing.event_editor.show(
                            ui,
                            document.root(),
                            scene,
                            &value,
                            &reference,
                            status,
                        )
                    {
                        value = std::borrow::Cow::Owned(next);
                        changed = true;
                        return;
                    }
                } else {
                    ui.label("キャンバスまたはレイヤーから要素を選択してください。");
                }

                if let Some(reference) = self.editing.layers.selected.as_ref()
                    && let Some((_, animation)) = self.visuals.animations.get_mut(reference)
                {
                    animation.show_dynamic_controls(
                        ui,
                        document.root(),
                        &mut self.visuals.next_animation_texture,
                    );
                }
                if self.editing.layers.selected.is_some() {
                    changed |= self.edit_record(ui, document, prepared, value.to_mut(), status);
                }
                if !self.error.is_empty() {
                    ui.collapsing("素材の読み込みエラー", |ui| {
                        ui.label(&self.error);
                    });
                }
            });
        if changed {
            match serde_json::to_string_pretty(&value) {
                Ok(text) => document.text = text,
                Err(error) => *status = error.to_string(),
            }
        }
    }

    fn edit_record(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        prepared: &PreparedDocument<'_>,
        value: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        if let Some(reference) = self.editing.layers.selected.as_ref().cloned()
            && let Some(record) = scene::record(value, &reference, &prepared.layout)
        {
            let is_shape = record["source"]["type"] == "shape";
            changed |= ui
                .push_id((&document.file, reference.as_str()), |ui| {
                    inspector::inspector(
                        ui,
                        record,
                        reference.parts().0 == scene_logic::edit::Kind::Image,
                        status,
                    )
                })
                .inner;
            if let Some(kind) = self
                .editing
                .layers
                .selected
                .as_ref()
                .map(|reference| reference.parts().0)
            {
                if is_shape {
                    changed |= ui
                        .push_id((&document.file, reference.as_str(), "shape"), |ui| {
                            shape_fields(ui, record, status)
                        })
                        .inner;
                } else {
                    changed |= self.replace_material(ui, document.root(), record, kind, status);
                }
                if kind == scene_logic::edit::Kind::Button {
                    changed |=
                        self.editing
                            .transition_editor
                            .show(ui, document.root(), record, status);
                }
                if !matches!(
                    kind,
                    scene_logic::edit::Kind::Background
                        | scene_logic::edit::Kind::Bgm
                        | scene_logic::edit::Kind::Se
                ) {
                    changed |= self
                        .editing
                        .text_editor
                        .show(ui, document.root(), record, status);
                }
            }
            if !is_shape && let Some(reference) = self.editing.layers.selected.as_ref() {
                changed |=
                    self.editing
                        .source_editor
                        .show(ui, document.root(), reference, record, status);
            }
            if let Some(reference) = self.editing.layers.selected.as_ref()
                && reference.parts().0 == scene_logic::edit::Kind::Window
            {
                changed |=
                    self.editing
                        .window_editor
                        .show(ui, document.root(), reference, record, status);
            }
            if !is_shape {
                changed |= self.editing.uv_editor.show(
                    ui,
                    document.root(),
                    record,
                    self.editing
                        .layers
                        .selected
                        .as_ref()
                        .is_some_and(|r| r.parts().0 == scene_logic::edit::Kind::Image),
                    status,
                );
            }
            ui.push_id((&document.file, reference.as_str(), "asset-json"), |ui| {
                ui.collapsing("詳細プロパティ（JSON）", |ui| {
                    changed |=
                        crate::json_editor::show(ui, record, ui.id().with("asset-property-tree"));
                });
            });
        }

        changed
    }
}

pub(in crate::scene_view) fn shape_fields(
    ui: &mut egui::Ui,
    record: &mut Value,
    status: &mut String,
) -> bool {
    let mut candidate = record.clone();
    let source = &mut candidate["source"];
    ui.separator();
    ui.strong(if source["geometry"] == "rectangle" {
        "矩形"
    } else {
        "楕円"
    });
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [("width", "幅"), ("height", "高さ")] {
            ui.label(label);
            let mut size = source[key].as_f64().unwrap_or(1.0);
            if crate::widgets::numeric_input::drag(ui, &mut size, |field| {
                field.range(f64::MIN_POSITIVE..=8192.0).suffix(" px")
            })
            .changed()
            {
                source[key] = serde_json::json!(size);
            }
        }
    });
    if source["geometry"] == "rectangle" {
        shape_length(ui, source, "border_radius", "角丸半径");
        shape_choice(
            ui,
            source,
            "corner_curve",
            "角丸曲線",
            [("circular", "円弧"), ("superellipse", "スーパー楕円")],
        );
        let radius = source["border_radius"].as_f64().unwrap_or_default();
        // The rendered radius is bounded by half the shorter side.
        let limit = source["width"]
            .as_f64()
            .unwrap_or_default()
            .min(source["height"].as_f64().unwrap_or_default())
            / 2.0;
        if radius > limit {
            ui.weak(format!("描画時の角丸半径は {limit} px"));
        }
    }
    ui.push_id("body-fill", |ui| {
        ui.strong("本体の塗り");
        fill_fields(ui, &mut source["fill"]);
    });
    let mut enabled = source.get("border").is_some();
    if ui.checkbox(&mut enabled, "枠を設定").changed() {
        if enabled {
            source["border"] = serde_json::json!({"width":2,"fill":{"color":"#000000"}});
        } else if let Some(fields) = source.as_object_mut() {
            fields.shift_remove("border");
        }
    }
    if enabled {
        ui.push_id("border", |ui| {
            shape_choice(
                ui,
                &mut source["border"],
                "position",
                "枠の位置",
                [("inside", "内側"), ("outside", "外側")],
            );
            shape_length(ui, &mut source["border"], "width", "枠幅");
            fill_fields(ui, &mut source["border"]["fill"]);
        });
    }
    if let Ok(Some(shape)) = scene_logic::document::Shape::from_image(&candidate)
        && shape.size != shape.render_size()
    {
        let [w, h] = shape.render_size();
        ui.weak(format!("枠を含む外寸 {w} × {h} px"));
    }
    if candidate == *record {
        return false;
    }
    match scene_logic::document::Shape::from_image(&candidate) {
        Ok(Some(_)) => {
            *record = candidate;
            true
        }
        _ => {
            *status = "図形の寸法または塗りの設定が不正です。".into();
            false
        }
    }
}

fn gradient_fields(ui: &mut egui::Ui, fill: &mut Value) {
    let mut angle = fill["angle"].as_f64().unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.label("方向（度）");
        if crate::widgets::numeric_input::drag(ui, &mut angle, |field| field.range(0.0..=359.999))
            .changed()
        {
            fill["angle"] = serde_json::json!(angle);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (label, degrees) in [("右", 0), ("下", 90), ("左", 180), ("上", 270)] {
            if ui.small_button(label).clicked() {
                fill["angle"] = serde_json::json!(degrees);
            }
        }
    });
    let Some(stops) = fill["stops"].as_array_mut() else {
        return;
    };
    let count = stops.len();
    let positions: Vec<_> = stops
        .iter()
        .map(|stop| stop["at"].as_f64().unwrap_or_default())
        .collect();
    let mut remove = None;
    for (index, stop) in stops.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut at = stop["at"].as_f64().unwrap_or_default();
                let min = index.checked_sub(1).map_or(0.0, |i| positions[i].next_up());
                let max = positions.get(index + 1).map_or(100.0, |at| at.next_down());
                if crate::widgets::numeric_input::drag(ui, &mut at, |field| {
                    field.range(min..=max).suffix("%")
                })
                .changed()
                {
                    stop["at"] = serde_json::json!(at);
                }
                color_field(ui, &mut stop["color"]);
                if ui
                    .add_enabled(count > 2, egui::Button::new("削除"))
                    .clicked()
                {
                    remove = Some(index);
                }
            })
        });
    }
    if let Some(index) = remove {
        stops.remove(index);
    }
    if ui
        .add_enabled(stops.len() < 64, egui::Button::new("停止点を追加"))
        .clicked()
        && let Some((index, pair)) = stops.windows(2).enumerate().max_by(|(_, a), (_, b)| {
            let interval = |rows: &[Value]| {
                rows[1]["at"].as_f64().unwrap_or_default()
                    - rows[0]["at"].as_f64().unwrap_or_default()
            };
            interval(a).total_cmp(&interval(b))
        })
    {
        let start = pair[0]["at"].as_f64().unwrap_or_default();
        let end = pair[1]["at"].as_f64().unwrap_or_default();
        // The new stop is halfway between its neighbors.
        let at = (start + end) / 2.0;
        if start < at
            && at < end
            && let (Some(left), Some(right)) = (
                decode_color(&pair[0]["color"]),
                decode_color(&pair[1]["color"]),
            )
        {
            // A midpoint uses the component-wise mean of its two neighbors.
            let rgba = std::array::from_fn(|i| {
                (u16::from(left[i]) + u16::from(right[i])).div_ceil(2) as u8
            });
            stops.insert(
                index + 1,
                serde_json::json!({"at":at,"color":encode_color(rgba)}),
            );
        }
    }
}

fn shape_length(ui: &mut egui::Ui, value: &mut Value, key: &str, label: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut length = value[key].as_f64().unwrap_or_default();
        if crate::widgets::numeric_input::drag(ui, &mut length, |field| {
            field.range(0.0..=f64::MAX).suffix(" px")
        })
        .changed()
        {
            value[key] = serde_json::json!(length);
        }
    });
}

fn fill_fields(ui: &mut egui::Ui, fill: &mut Value) {
    if fill.get("color").is_some() {
        if ui.button("グラデーションに変更").clicked() {
            let color = fill["color"].clone();
            *fill = serde_json::json!({"angle":0,"stops":[{"at":0,"color":color},{"at":100,"color":color}]});
        }
    } else if ui.button("単色に変更").clicked() {
        let color = fill["stops"][0]["color"].clone();
        *fill = serde_json::json!({"color":color});
    }
    if fill["color"].is_string() {
        ui.horizontal_wrapped(|ui| {
            ui.label("色");
            color_field(ui, &mut fill["color"]);
        });
    } else {
        gradient_fields(ui, fill);
    }
}

fn color_field(ui: &mut egui::Ui, value: &mut Value) {
    let mut text = value.as_str().unwrap_or_default().to_owned();
    if let Some(mut rgba) = decode_color(value)
        && ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed()
    {
        text = encode_color(rgba);
    }
    crate::widgets::numeric_input::deferred_text(
        ui,
        &mut text,
        crate::widgets::numeric_input::Step::Unit,
        |field| field.desired_width(92.0).hint_text("#RRGGBBAA"),
    );
    *value = serde_json::json!(text);
}

fn decode_color(value: &Value) -> Option<[u8; 4]> {
    let hex = value.as_str()?.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let raw = u32::from_str_radix(hex, 16).ok()?;
    Some(if hex.len() == 6 {
        ((raw << 8) | 255).to_be_bytes()
    } else {
        raw.to_be_bytes()
    })
}

fn encode_color([r, g, b, a]: [u8; 4]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

fn shape_choice(
    ui: &mut egui::Ui,
    value: &mut Value,
    field: &str,
    label: &str,
    options: [(&str, &str); 2],
) {
    let selected = value[field].as_str().unwrap_or(options[0].0).to_owned();
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        for (key, title) in options {
            if ui.selectable_label(selected == key, title).clicked() && selected != key {
                value[field] = serde_json::json!(key);
            }
        }
    });
}
