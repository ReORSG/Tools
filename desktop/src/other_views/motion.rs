use super::set_text;
use eframe::egui;
use serde_json::json;
use tools_desktop::Document;
#[derive(Default)]
pub struct MotionEditor {
    sequence: usize,
    stage: usize,
    preview: super::motion_preview::MotionPreview,
    actors: super::motion_actors::ActorPanel,
    presets: super::motion_presets::PresetPanel,
}
impl MotionEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let Ok(mut project) =
            tools_core::json::parse(doc.text.as_bytes(), tools_platform::write::MAX_WRITE)
        else {
            return;
        };
        if self.presets.show(ui, doc, &mut project, status) {
            set_text(doc, &project, status);
            return;
        }
        if self.actors.show(ui, doc, &mut project, status) {
            set_text(doc, &project, status);
            return;
        }
        let Some(sequences) = project["sequences"].as_array_mut() else {
            return;
        };
        if sequences.is_empty() {
            return;
        }
        self.sequence = self.sequence.min(sequences.len() - 1);
        egui::ComboBox::from_id_salt("motion-sequence")
            .selected_text(
                sequences[self.sequence]["action"]
                    .as_str()
                    .unwrap_or("Sequence"),
            )
            .show_ui(ui, |ui| {
                for (index, sequence) in sequences.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.sequence,
                        index,
                        sequence["action"].as_str().unwrap_or("Sequence"),
                    );
                }
            });
        let sequence = &mut sequences[self.sequence];
        let Some(stages) = sequence["stages"].as_array() else {
            return;
        };
        if stages.is_empty() {
            return;
        }
        self.stage = self.stage.min(stages.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (index, stage) in stages.iter().enumerate() {
                ui.selectable_value(&mut self.stage, index, stage.as_str().unwrap_or("Stage"));
            }
        });
        let id = sequence["id"].clone();
        let stage_count = stages.len();
        let mut new_wait = None;
        let mut changed = false;
        if let Some(mut wait) = sequence["wait_after_ticks"][self.stage].as_u64() {
            ui.horizontal(|ui| {
                ui.label("Wait ticks");
                if ui
                    .add_enabled(
                        self.stage + 1 < stage_count,
                        egui::DragValue::new(&mut wait),
                    )
                    .changed()
                {
                    new_wait = Some(wait);
                }
            });
        }
        if let Some(ticks) = new_wait {
            match tools_core::motion_edit::edit(
                &project,
                "set_wait",
                &json!({"sequence_id":id,"index":self.stage,"ticks":ticks}),
                vec![],
            ) {
                Ok(value) => {
                    project = value;
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        let mut action = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.stage > 0, egui::Button::new("Move left"))
                .clicked()
            {
                action = Some(self.stage - 1);
            }
            if ui
                .add_enabled(
                    self.stage + 1 < stage_count,
                    egui::Button::new("Move right"),
                )
                .clicked()
            {
                action = Some(self.stage + 1);
            }
        });
        if let Some(target) = action {
            match tools_core::motion_edit::edit(
                &project,
                "reorder_stage",
                &json!({"sequence_id":id,"source_index":self.stage,"target_index":target}),
                vec![],
            ) {
                Ok(value) => {
                    project = value;
                    self.stage = target;
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        ui.collapsing("Motion preview", |ui| {
            self.preview
                .show(ui, doc, &project, self.sequence, self.stage, status)
        });
        if changed {
            set_text(doc, &project, status);
        }
    }
}
