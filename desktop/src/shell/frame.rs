use super::App;
use eframe::egui;

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.wait_for_dictionary(ctx) {
            return;
        }
        self.shortcut_windows(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_leave() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.menu(ctx);
        self.files_panel(ctx);
        self.quest_windows(ctx);
        egui::TopBottomPanel::bottom("status")
            .exact_height(28.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("通知履歴").clicked() {
                        self.notices.open = true;
                    }
                    if !self.status.is_empty() && ui.small_button("消去").clicked() {
                        self.status.clear();
                    }
                    let response = ui
                        .add(
                            egui::Label::new(&self.status)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&self.status);
                    if response.clicked() {
                        self.notices.open = true;
                    }
                });
            });
        self.document_panel(ctx);
        if let Some((file, due)) = &self.draft_due {
            if let Some(document) = &self.document
                && document.file == *file
                && document.dirty()
            {
                if std::time::Instant::now() >= *due {
                    if let Err(error) = document.save_draft() {
                        self.status = error;
                    }
                    self.draft_due = None;
                } else {
                    ctx.request_repaint_after(
                        due.saturating_duration_since(std::time::Instant::now()),
                    );
                }
            } else {
                self.draft_due = None;
            }
        }
        self.remember_workspace();
        self.notices.record(&self.status);
        self.notices.show(ctx);
    }
}
