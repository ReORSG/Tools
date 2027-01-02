use super::*;
impl App {
    pub(super) fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu")
            .min_height(38.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("制作ツール");
                    ui.separator();
                    if ui.button("ホーム").clicked() {
                        self.go_home();
                    }
                    ui.toggle_value(&mut self.navigation_visible, "ツール");
                    if !self.home
                        && !matches!(self.editor, Editor::Dictionary | Editor::ForbiddenWords)
                    {
                        ui.toggle_value(&mut self.files_visible, "ファイル");
                    }
                    ui.label(if self.home {
                        "ツール一覧"
                    } else {
                        editor_title(self.editor)
                    });
                    if ui.button("ツール検索").clicked() {
                        self.tool_search = true;
                        self.tool_query.clear();
                        self.focus_tool_search = true;
                    }
                    if ui.button("公開データ出力").clicked() {
                        self.publication_open = true;
                    }
                    if ui.button("操作ヘルプ").clicked() {
                        self.shortcut_help = true;
                    }
                });
            });
        if self.navigation_visible {
            egui::SidePanel::left("tool-navigation")
                .exact_width(156.0)
                .resizable(false)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (label, editors) in [
                            ("制作", &[Editor::Scene, Editor::Motion, Editor::Atlas][..]),
                            (
                                "ゲーム設計",
                                &[
                                    Editor::Quest,
                                    Editor::QuestRoutes,
                                    Editor::Formation,
                                    Editor::Gacha,
                                ][..],
                            ),
                            (
                                "マスターデータ",
                                &[
                                    Editor::Character,
                                    Editor::Skill,
                                    Editor::Ability,
                                    Editor::Tactics,
                                    Editor::OfflineItem,
                                ][..],
                            ),
                            (
                                "素材管理",
                                &[Editor::Dictionary, Editor::ForbiddenWords][..],
                            ),
                        ] {
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new(label).weak().small());
                            for &editor in editors {
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 30.0],
                                        egui::Button::new(editor_title(editor))
                                            .selected(!self.home && self.editor == editor),
                                    )
                                    .clicked()
                                {
                                    self.change_editor(editor);
                                }
                            }
                        }
                    });
                });
        }
        if self.publication_open {
            let clean = !self.dirty();
            egui::Window::new("公開データ出力")
                .open(&mut self.publication_open)
                .collapsible(false)
                .show(ctx, |ui| {
                    self.publication
                        .show(ui, self.root.as_deref(), clean, &mut self.status)
                });
        }
    }
}
