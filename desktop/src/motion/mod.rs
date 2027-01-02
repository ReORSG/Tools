mod motion_actors;
mod motion_presets;
use crate::asset_views::MotionPreview;
use crate::json_form::set_text;
use eframe::egui;
use serde_json::{Value, json};
use tools_desktop::Document;

#[derive(Default)]
pub struct MotionEditor {
    sequence: usize,
    stage: usize,
    section: usize,
    tick: f64,
    playing: bool,
    new_motion: String,
    marker: String,
    identity: Option<(std::path::PathBuf, String)>,
    preview: MotionPreview,
    actors: motion_actors::ActorPanel,
    presets: motion_presets::PresetPanel,
}
impl MotionEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let identity = (doc.root().to_owned(), doc.file.clone());
        if self.identity.as_ref() != Some(&identity) {
            *self = Self::default();
            self.identity = Some(identity);
        }
        let mut project =
            match tools_core::json::parse(doc.text.as_bytes(), tools_platform::write::MAX_WRITE) {
                Ok(project) => project,
                Err(error) => {
                    self.playing = false;
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("モーションを読み込めません。{error}"),
                    );
                    return;
                }
            };
        ui.horizontal(|ui| {
            for (index, label) in ["タイムライン", "素材・アクター", "プリセット"]
                .into_iter()
                .enumerate()
            {
                if ui
                    .selectable_value(&mut self.section, index, label)
                    .changed()
                {
                    self.playing = false;
                }
            }
        });
        ui.separator();
        let changed = match self.section {
            1 => self.actors.show(ui, doc, &mut project, status),
            2 => self.presets.show(ui, doc, &mut project, status),
            _ => self.timeline(ui, doc, &mut project, status),
        };
        if changed {
            set_text(doc, &project, status);
        }
    }

    fn timeline(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        project: &mut Value,
        status: &mut String,
    ) -> bool {
        let Some(sequences) = project["sequences"].as_array() else {
            return false;
        };
        if sequences.is_empty() {
            ui.label("素材を登録し、アクターとシーケンスを作成してください。");
            if ui.button("素材・アクター設定へ").clicked() {
                self.section = 1;
            }
            return false;
        }
        self.sequence = self.sequence.min(sequences.len() - 1);
        let previous = self.sequence;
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
                        format!(
                            "{}  {}",
                            index + 1,
                            sequence["action"].as_str().unwrap_or("Sequence")
                        ),
                    );
                }
            });
        let sequence = &sequences[self.sequence];
        let id = sequence["id"].clone();
        let actor_id = sequence["actor_id"].clone();
        let Some(stages) = sequence["stages"].as_array() else {
            return false;
        };
        if stages.is_empty() {
            return false;
        }
        self.stage = self.stage.min(stages.len() - 1);
        let timeline = tools_core::motion::resolve_timeline(project);
        let intervals = timeline
            .intervals
            .iter()
            .filter(|interval| interval.sequence_id == id.as_str().unwrap_or_default())
            .collect::<Vec<_>>();
        let total = intervals.last().map_or(0, |interval| {
            interval.next_start_tick.max(interval.end_tick)
        });
        if previous != self.sequence {
            self.stage = 0;
            self.tick = intervals
                .first()
                .map_or(0.0, |interval| interval.start_tick as f64);
            self.playing = false;
        }
        self.playback(ui, total);
        if let Some(interval) = intervals.iter().find(|interval| {
            (interval.start_tick as f64..interval.next_start_tick.max(interval.end_tick) as f64)
                .contains(&self.tick)
        }) {
            self.stage = interval.stage_index;
        }
        let selected = self.draw_timeline(ui, &intervals, total);
        if let Some(index) = selected {
            self.stage = index;
            if let Some(interval) = intervals
                .iter()
                .find(|interval| interval.stage_index == index)
            {
                self.tick = interval.start_tick as f64;
            }
            self.playing = false;
        }
        let interval = intervals
            .iter()
            .find(|interval| interval.stage_index == self.stage);
        // Stage-local seconds = elapsed timeline ticks / 60; the last authored frame is held during a gap.
        let seconds = interval.map_or(0.0, |interval| {
            ((self.tick - interval.start_tick as f64).max(0.0).min(
                interval
                    .end_tick
                    .saturating_sub(interval.start_tick)
                    .saturating_sub(1) as f64,
            )) / 60.0
        });
        self.preview.show(
            ui,
            doc,
            project,
            (self.sequence, self.stage, seconds),
            status,
        );
        ui.separator();
        let mut action = None;
        let count = stages.len();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "Motion {}: {}",
                self.stage + 1,
                stages[self.stage].as_str().unwrap_or_default()
            ));
            if ui
                .add_enabled(self.stage > 0, egui::Button::new("前へ"))
                .clicked()
            {
                action = Some((
                    "reorder_stage",
                    json!({"sequence_id":id,"source_index":self.stage,"target_index":self.stage-1}),
                    vec![],
                    self.stage - 1,
                ));
            }
            if ui
                .add_enabled(self.stage + 1 < count, egui::Button::new("後へ"))
                .clicked()
            {
                action = Some((
                    "reorder_stage",
                    json!({"sequence_id":id,"source_index":self.stage,"target_index":self.stage+1}),
                    vec![],
                    self.stage + 1,
                ));
            }
            if ui
                .add_enabled(count > 1, egui::Button::new("削除"))
                .clicked()
            {
                action = Some((
                    "remove_stage",
                    json!({"sequence_id":id,"index":self.stage}),
                    vec![],
                    self.stage.min(count - 2),
                ));
            }
        });
        if self.stage + 1 < count
            && let Some(mut wait) = sequence["wait_after_ticks"][self.stage].as_u64()
        {
            ui.horizontal(|ui| {
                ui.label("次のMotionまで待機（Tick）");
                if crate::widgets::numeric_input::drag(ui, &mut wait, |field| {
                    field.range(0..=tools_core::motion::MAX_TICKS)
                })
                .changed()
                {
                    action = Some((
                        "set_wait",
                        json!({"sequence_id":id,"index":self.stage,"ticks":wait}),
                        vec![],
                        self.stage,
                    ));
                }
            });
        }
        let motions = project["actors"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|actor| actor["id"] == actor_id)
            .and_then(|actor| {
                project["assets"][actor["source_ref"].as_str()?]["armatures"]
                    [actor["armature_name"].as_str()?]
                .as_object()
            });
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("motion-add")
                .selected_text(if self.new_motion.is_empty() {
                    "Motionを選択"
                } else {
                    &self.new_motion
                })
                .show_ui(ui, |ui| {
                    if let Some(motions) = motions {
                        for key in motions
                            .keys()
                            .filter(|key| tools_core::motion_edit::MOTIONS.contains(&key.as_str()))
                        {
                            ui.selectable_value(&mut self.new_motion, key.clone(), key);
                        }
                    }
                });
            if ui
                .add_enabled(!self.new_motion.is_empty(), egui::Button::new("後ろに追加"))
                .clicked()
            {
                action = Some((
                    "insert_stage",
                    json!({"sequence_id":id,"index":self.stage+1,"motion":self.new_motion}),
                    motion_actors::new_ids("stage", 1),
                    self.stage + 1,
                ));
            }
        });
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("motion-marker")
                .selected_text(if self.marker.is_empty() {
                    "イベントを選択"
                } else {
                    &self.marker
                })
                .show_ui(ui, |ui| {
                    for kind in tools_core::motion_edit::EVENTS {
                        ui.selectable_value(&mut self.marker, (*kind).into(), *kind);
                    }
                });
            if ui
                .add_enabled(
                    !self.marker.is_empty() && !intervals.is_empty(),
                    egui::Button::new("現在位置にマーカー追加"),
                )
                .clicked()
            {
                action = Some((
                    "new_marker",
                    json!({"actor_id":actor_id,"tick":self.tick.round() as u64,"kind":self.marker}),
                    motion_actors::new_ids("marker", 1),
                    self.stage,
                ));
            }
        });
        if let Some(markers) = project["markers"].as_array() {
            ui.collapsing("イベント一覧", |ui| {
                for marker in markers {
                    ui.horizontal(|ui| {
                        ui.label(marker["type"].as_str().unwrap_or_default());
                        ui.label(marker["label"].as_str().unwrap_or_default());
                    });
                }
            });
        }
        if !timeline.issues.is_empty() {
            ui.collapsing("タイムラインの検証結果", |ui| {
                for issue in &timeline.issues {
                    ui.label(&issue.message_ja);
                }
            });
        }
        if let Some((op, input, ids, selected)) = action {
            match tools_core::motion_edit::edit(project, op, &input, ids) {
                Ok(next) => {
                    *project = next;
                    self.stage = selected;
                    self.playing = false;
                    *status = String::new();
                    true
                }
                Err(error) => {
                    *status = error;
                    false
                }
            }
        } else {
            false
        }
    }

    fn playback(&mut self, ui: &mut egui::Ui, total: u64) {
        let max = total.saturating_sub(1) as f64;
        self.tick = self.tick.clamp(0.0, max);
        ui.horizontal(|ui| {
            if ui
                .button(if self.playing { "停止" } else { "再生" })
                .clicked()
            {
                if self.tick >= max {
                    self.tick = 0.0;
                }
                self.playing = !self.playing;
            }
            if ui.button("先頭").clicked() {
                self.tick = 0.0;
                self.playing = false;
            }
            if ui.button("◀").clicked() {
                self.tick = (self.tick - 1.0).max(0.0);
                self.playing = false;
            }
            if ui.button("▶").clicked() {
                self.tick = (self.tick + 1.0).min(max);
                self.playing = false;
            }
            let slider_changed = ui
                .add(
                    egui::Slider::new(&mut self.tick, 0.0..=max)
                        .integer()
                        .show_value(false),
                )
                .changed();
            let field = crate::widgets::numeric_input::drag(ui, &mut self.tick, |field| {
                field.range(0.0..=max).max_decimals(0).suffix(" tick")
            });
            if slider_changed || field.changed() || field.response.has_focus() {
                self.playing = false;
            }
            ui.label(format!("/ {total} tick"));
        });
        if !ui.ctx().wants_keyboard_input() {
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
                self.playing = !self.playing;
            }
            for (key, step) in [(egui::Key::ArrowLeft, -1.0), (egui::Key::ArrowRight, 1.0)] {
                if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                    self.tick = (self.tick + step).clamp(0.0, max);
                    self.playing = false;
                }
            }
        }
        if self.playing {
            self.tick = (self.tick + f64::from(ui.input(|input| input.stable_dt)) * 60.0).min(max);
            if self.tick >= max {
                self.playing = false;
            } else {
                ui.ctx().request_repaint();
            }
        }
    }

    fn draw_timeline(
        &self,
        ui: &mut egui::Ui,
        intervals: &[&tools_core::motion::Interval],
        total: u64,
    ) -> Option<usize> {
        let (response, painter) = ui.allocate_painter(
            egui::vec2(ui.available_width().max(1.0), 56.0),
            egui::Sense::click(),
        );
        let rect = response.rect;
        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(16, 23, 34));
        if total == 0 {
            return None;
        }
        // Timeline x = start of track + tick / total ticks × track width.
        let position = |tick: u64| rect.left() + rect.width() * (tick as f64 / total as f64) as f32;
        let mut selected = None;
        for interval in intervals {
            let start = position(interval.start_tick);
            let end = position(interval.end_tick);
            let next = position(interval.next_start_tick.max(interval.end_tick));
            let segment = egui::Rect::from_min_max(
                egui::pos2(start, rect.top() + 3.0),
                egui::pos2(end.max(start + 1.0), rect.bottom() - 3.0),
            );
            painter.rect_filled(
                segment,
                3.0,
                if interval.stage_index == self.stage {
                    egui::Color32::from_rgb(52, 110, 160)
                } else {
                    egui::Color32::from_rgb(35, 75, 112)
                },
            );
            if next > end {
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(end, segment.top()),
                        egui::pos2(next, segment.bottom()),
                    ),
                    0.0,
                    egui::Color32::from_rgb(75, 85, 100),
                );
            }
            if segment.width() > 18.0 {
                painter.with_clip_rect(segment).text(
                    segment.center(),
                    egui::Align2::CENTER_CENTER,
                    &interval.motion,
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                );
            }
            if response.clicked()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|point| point.x >= start && point.x < next)
            {
                selected = Some(interval.stage_index);
            }
        }
        let x = position(self.tick.round() as u64);
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(2.0, egui::Color32::from_rgb(120, 192, 255)),
        );
        selected
    }
}
