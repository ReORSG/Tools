use super::*;
impl SceneEditor {
    pub(super) fn panes(&self, ui: &mut egui::Ui, embedded: bool) -> (egui::Ui, egui::Ui) {
        let available = ui.available_size();
        let (workspace, _) = ui.allocate_exact_size(
            egui::vec2(
                available.x.max(1.0),
                available.y.max(if embedded { 1.0 } else { 160.0 }),
            ),
            egui::Sense::hover(),
        );
        let gap = 8.0;
        // Inspector width = min(max(36% of workspace, 215), 48% of workspace).
        let inspector_width = if self.preview {
            0.0
        } else {
            (workspace.width() * 0.36)
                .max(215.0)
                .min(workspace.width() * 0.48)
        };
        let left_rect = egui::Rect::from_min_max(
            workspace.min,
            egui::pos2(
                workspace.right() - inspector_width - if self.preview { 0.0 } else { gap },
                workspace.bottom(),
            ),
        );
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(
                (left_rect.right() + gap).min(workspace.right()),
                workspace.top(),
            ),
            workspace.max,
        );
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-workspace-left")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-workspace-right")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        (left, right)
    }
    pub(super) fn embedded_preview(
        &mut self,
        right: &mut egui::Ui,
        document: &mut Document,
        status: &mut String,
    ) {
        let preview_width = right.available_width().max(1.0);
        // Fit a 16:9 preview within 45% of the remaining height.
        let preview_height =
            (preview_width * 9.0 / 16.0).min((right.available_height() * 0.45).max(1.0));
        let (preview_rect, _) = right.allocate_exact_size(
            egui::vec2(preview_width, preview_height),
            egui::Sense::hover(),
        );
        let mut preview_ui = right.new_child(
            egui::UiBuilder::new()
                .id_salt("scene-interactive-preview")
                .max_rect(preview_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        preview_ui.set_clip_rect(preview_rect);
        let editor_focus = self.workspace_id;
        std::mem::swap(&mut self.scroll, &mut self.preview_scroll);
        std::mem::swap(&mut self.gpu_texture, &mut self.preview_gpu_texture);
        self.preview = true;
        self.show_scene(&mut preview_ui, document, status, false, true);
        self.preview = false;
        std::mem::swap(&mut self.scroll, &mut self.preview_scroll);
        std::mem::swap(&mut self.gpu_texture, &mut self.preview_gpu_texture);
        self.workspace_id = editor_focus;
    }
}
