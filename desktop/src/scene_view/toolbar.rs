use super::*;
#[derive(Default)]
pub(super) struct ToolbarUpdate {
    pub(super) preview_changed: bool,
    pub(super) refresh: bool,
}
impl SceneEditor {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
        destination: bool,
        scene: &SceneDocument,
        value: &mut Value,
    ) -> Option<ToolbarUpdate> {
        let mut preview_changed = false;
        let mut refresh = false;
        {
            ui.horizontal_wrapped(|ui| {
                if !destination {
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("別シーンからコピー"))
                        .clicked()
                        && let Err(error) = self.import_scene.open(document)
                    {
                        *status = error;
                    }
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("要素を追加"))
                        .clicked()
                    {
                        self.create_position = None;
                        self.create_mode = creation::Mode::Normal;
                        self.add_open = true;
                    }
                    if ui
                        .add_enabled(!self.preview, egui::Button::new("スクロール・グループ"))
                        .clicked()
                    {
                        self.groups_open = true;
                    }
                    preview_changed = ui.checkbox(&mut self.preview, "操作プレビュー").changed();
                }
                if ui.button("音声管理").clicked() {
                    self.audio_open = true;
                }
                refresh = ui.button("素材を再読込").clicked();
                if self.preview {
                    self.playback.controls(ui, &mut self.pointer);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.preview_condition)
                            .hint_text("試験用の遷移条件")
                            .char_limit(128)
                            .desired_width(130.0),
                    );
                }
            });
            if !destination
                && let Some((next, selected)) =
                    self.import_scene.show(ui.ctx(), document, scene, status)
            {
                match scene::edited_value(value, next).and_then(|next| {
                    serde_json::to_string_pretty(&next).map_err(|error| error.to_string())
                }) {
                    Ok(text) => {
                        document.text = text;
                        self.layers.selected = selected.last().cloned();
                        self.layers.selected_roots = selected;
                        status.clear();
                    }
                    Err(error) => *status = error,
                }
                return None;
            }
            if !destination
                && !self.preview
                && self
                    .overlays
                    .edit(ui, document.root(), scene, value, status)
            {
                match serde_json::to_string_pretty(value) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                }
                return None;
            }
            if self.audio_open
                && let Ok(layout) = scene.layout()
            {
                let mut open = self.audio_open;
                egui::Window::new("音声管理")
                    .open(&mut open)
                    .vscroll(true)
                    .show(ui.ctx(), |ui| self.audio.show(ui, document.root(), &layout));
                self.audio_open = open;
            }
            let mut inserted = None;
            if !destination && self.add_open {
                let mut open = self.add_open;
                egui::Window::new("要素を追加")
                    .open(&mut open)
                    .default_width(420.0)
                    .show(ui.ctx(), |ui| {
                        inserted = self.insert_panel(ui, document, scene, value, status);
                    });
                self.add_open = open;
            }
            if let Some(next) = inserted {
                match serde_json::to_string_pretty(&next) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                };
                self.add_open = false;
                return None;
            }
            if !destination
                && self
                    .background_editor
                    .show(ui, document.root(), scene, value, status)
            {
                match serde_json::to_string_pretty(value) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                }
                return None;
            }
            let mut grouped = None;
            if !destination && self.groups_open {
                let mut open = self.groups_open;
                egui::Window::new("スクロール・グループ")
                    .open(&mut open)
                    .vscroll(true)
                    .show(ui.ctx(), |ui| {
                        grouped = self.group_panel.show(ui, scene, value, status);
                    });
                self.groups_open = open;
            }
            if let Some(next) = grouped {
                match serde_json::to_string_pretty(&next) {
                    Ok(text) => document.text = text,
                    Err(error) => *status = error.to_string(),
                };
                return None;
            }
        }
        Some(ToolbarUpdate {
            preview_changed,
            refresh,
        })
    }
}
