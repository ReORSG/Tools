use crate::scene_view::{Value, egui, properties::material_picker, scene};
use scene_logic::text::{FontRef, Label, MAX_OWNER_LABELS};

#[derive(Default)]
pub(in crate::scene_view) struct TextEditor {
    open_requested: bool,
    draft: Option<Draft>,
    picker: material_picker::MaterialPicker,
}
struct Draft {
    labels: Vec<Value>,
    default_color: &'static str,
    selected: usize,
    previous: Value,
    preview: Option<egui::TextureHandle>,
    error: String,
}

fn label(value: &Value) -> Result<Label<'_>, String> {
    let text = value["text"].as_str().ok_or("文字列が不正です。")?;
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err("テキストに使用できない制御文字があります。".into());
    }
    let size = value["font_size"]
        .as_u64()
        .and_then(|size| u16::try_from(size).ok())
        .ok_or("フォントサイズが不正です。")?;
    let font = FontRef::new(
        value["font"]
            .as_str()
            .ok_or("フォントを選択してください。")?,
    )
    .map_err(|e| format!("{e:?}"))?;
    Label::new(
        text,
        [
            value["offset_x"].as_f64().ok_or("X座標不正")?,
            value["offset_y"].as_f64().ok_or("Y座標不正")?,
        ],
        font,
        size,
        value["color"].as_str().ok_or("色が不正です。")?,
    )
    .map_err(|e| format!("{e:?}"))
}

impl TextEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.open_requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.draft.is_some()
    }
    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        record: &mut Value,
        status: &mut String,
    ) -> bool {
        ui.separator();
        ui.strong(format!(
            "テキスト（{}件）",
            record["texts"].as_array().map_or(0, Vec::len)
        ));
        if std::mem::take(&mut self.open_requested) || ui.button("テキストを編集").clicked()
        {
            self.draft = Some(Draft {
                default_color: if record.get("slice_mode").is_some()
                    && record["file"]
                        .as_str()
                        .is_some_and(scene::is_common_frame12)
                {
                    "#E5D6C1FF"
                } else {
                    "#FFFFFFFF"
                },
                labels: record["texts"].as_array().cloned().unwrap_or_default(),
                selected: 0,
                previous: Value::Null,
                preview: None,
                error: String::new(),
            });
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let response =
            egui::Modal::new(egui::Id::new("scene-attached-text")).show(ui.ctx(), |ui| {
                ui.heading("アセットに紐づくテキスト");
                draft.toolbar(ui);
                draft.fields(ui, root, &mut self.picker);
                if !draft.error.is_empty() {
                    ui.label(&draft.error);
                }
                ui.horizontal(|ui| {
                    (
                        ui.button("適用").clicked(),
                        ui.button("キャンセル").clicked(),
                    )
                })
                .inner
            });
        if response.inner.0 {
            if let Err(error) = draft
                .labels
                .iter()
                .try_for_each(|value| label(value).map(|_| ()))
            {
                draft.error = error;
                return false;
            }
            if draft.labels.is_empty() {
                if let Some(fields) = record.as_object_mut() {
                    fields.shift_remove("texts");
                }
            } else {
                record["texts"] = serde_json::json!(draft.labels);
            }
            self.draft = None;
            self.picker.close();
            status.clear();
            return true;
        }
        if response.inner.1 || response.should_close() {
            self.draft = None;
            self.picker.close();
        }
        false
    }
}

impl Draft {
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(self.labels.len() < MAX_OWNER_LABELS, egui::Button::new("テキスト追加")).clicked() {
                let font = self.labels.get(self.selected).and_then(|value| value["font"].as_str()).unwrap_or_default().to_owned();
                self.labels.push(serde_json::json!({"text":"","offset_x":0,"offset_y":0,"font":font,"font_size":24,"color":self.default_color}));
                self.selected = self.labels.len() - 1;
            }
            if self.labels.is_empty() { return; }
            egui::ComboBox::from_id_salt("text-label-list").selected_text(format!("テキスト {}", self.selected + 1)).show_ui(ui, |ui| {
                for index in 0..self.labels.len() {
                    ui.selectable_value(&mut self.selected, index, format!("テキスト {}", index + 1));
                }
            });
            if ui.button("削除").clicked() {
                self.labels.remove(self.selected);
                self.selected = self.selected.min(self.labels.len().saturating_sub(1));
            }
            if ui.add_enabled(self.selected > 0, egui::Button::new("↑")).clicked() {
                self.labels.swap(self.selected, self.selected - 1);
                self.selected -= 1;
            }
            if ui.add_enabled(self.selected + 1 < self.labels.len(), egui::Button::new("↓")).clicked() {
                self.labels.swap(self.selected, self.selected + 1);
                self.selected += 1;
            }
        });
    }

    fn fields(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        picker: &mut material_picker::MaterialPicker,
    ) {
        let Some(value) = self.labels.get_mut(self.selected) else {
            return;
        };
        let mut text = value["text"].as_str().unwrap_or_default().to_owned();
        if ui
            .add(
                egui::TextEdit::multiline(&mut text)
                    .hint_text("表示する文字列")
                    .desired_rows(3)
                    .desired_width(420.0),
            )
            .changed()
        {
            value["text"] = serde_json::json!(text);
        }
        egui::Grid::new("scene-text-fields").show(ui, |ui| {
            for (key, label) in [("offset_x", "Xオフセット"), ("offset_y", "Yオフセット")]
            {
                let mut number = value[key].as_f64().unwrap_or_default();
                if crate::widgets::numeric_input::drag(ui, &mut number, |field| {
                    field
                        .prefix(format!("{label} "))
                        .range(-1_000_000.0..=1_000_000.0)
                })
                .changed()
                {
                    value[key] = serde_json::json!(number);
                }
            }
            ui.end_row();
            ui.label("フォントサイズ");
            let mut size = value["font_size"].as_u64().unwrap_or(24);
            if crate::widgets::numeric_input::drag(ui, &mut size, |field| field.range(1..=512))
                .changed()
            {
                value["font_size"] = serde_json::json!(size);
            }
            ui.end_row();
            ui.label("文字色 RGBA");
            let mut color = value["color"].as_str().unwrap_or_default().to_owned();
            if ui.text_edit_singleline(&mut color).changed() {
                value["color"] = serde_json::json!(color);
            }
            if let Some(hex) = color.strip_prefix('#').filter(|hex| hex.len() == 8)
                && let Ok(rgba) = u32::from_str_radix(hex, 16)
            {
                let [r, g, b, a] = rgba.to_be_bytes();
                let mut selected = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                if ui.color_edit_button_srgba(&mut selected).changed() {
                    let [r, g, b, a] = selected.to_srgba_unmultiplied();
                    value["color"] = serde_json::json!(format!("#{r:02X}{g:02X}{b:02X}{a:02X}"));
                }
            }
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("フォントを選択").clicked() {
                picker.begin_with_extensions(
                    root,
                    &["ttf", "otf", "ttc"],
                    value["font"].as_str().unwrap_or_default(),
                );
            }
            ui.label(value["font"].as_str().unwrap_or_default());
        });
        if let Some(choice) = picker.show(ui, root) {
            value["font"] = serde_json::json!(choice.path);
        }
        if self.previous != *value {
            self.previous = value.clone();
            self.preview = None;
            self.error.clear();
            match label(value).and_then(|label| scene::raster_label(root, label)) {
                Ok((_, pixels)) => {
                    self.preview = Some(ui.ctx().load_texture(
                        "attached-text-preview",
                        egui::ColorImage::from_rgba_unmultiplied(
                            pixels.size.map(|size| size as usize),
                            &pixels.rgba,
                        ),
                        egui::TextureOptions::LINEAR,
                    ))
                }
                Err(error) => self.error = error,
            }
        }
        if let Some(texture) = &self.preview {
            let size = texture.size_vec2();
            let scale = (420.0 / size.x.max(1.0))
                .min(180.0 / size.y.max(1.0))
                .min(1.0);
            ui.image((texture.id(), size * scale));
        }
    }
}
