use eframe::egui;
use std::collections::VecDeque;

const LIMIT: usize = 50;

#[derive(Default)]
pub struct NoticeHistory {
    last: String,
    entries: VecDeque<(String, String)>,
    pub open: bool,
}

impl NoticeHistory {
    pub fn record(&mut self, message: &str) {
        if self.last == message {
            return;
        }
        self.last = message.to_owned();
        if message.is_empty() {
            return;
        }
        if self.entries.len() == LIMIT {
            self.entries.pop_front();
        }
        let time = tools_desktop::backup_stamp().unwrap_or_default();
        self.entries.push_back((time, message.to_owned()));
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let response = egui::Modal::new(egui::Id::new("notice-history")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 48.0).clamp(1.0, 720.0));
            ui.heading("通知履歴");
            egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 150.0).max(1.0))
                .show(ui, |ui| {
                    if self.entries.is_empty() {
                        ui.label("この起動中の通知はありません。");
                    }
                    for (time, message) in self.entries.iter().rev() {
                        ui.horizontal_wrapped(|ui| {
                            ui.small(time);
                            if ui.button("コピー").clicked() {
                                ctx.copy_text(message.clone());
                            }
                        });
                        ui.add(egui::Label::new(message).selectable(true));
                        ui.separator();
                    }
                });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.entries.is_empty(), egui::Button::new("すべてコピー"))
                    .clicked()
                {
                    ctx.copy_text(
                        self.entries
                            .iter()
                            .map(|(time, message)| format!("{time}\n{message}"))
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    );
                }
                ui.button("閉じる").clicked()
            })
            .inner
        });
        if response.inner || response.should_close() {
            self.open = false;
        }
    }
}
