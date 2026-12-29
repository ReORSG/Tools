use super::*;
impl App {
    pub(super) fn home_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("ツール一覧");
        let search = list_ui::search(
            ui,
            "home-tool-search",
            &mut self.home_query,
            "名前・機能で検索（1件ならEnterで開く）",
            std::mem::take(&mut self.focus_home_search),
            true,
        );
        let mut chosen = None;
        let mut list = egui::ScrollArea::vertical();
        if search.changed {
            list = list.vertical_scroll_offset(0.0);
        }
        let mut matches = Vec::new();
        list.show(ui, |ui| {
            let mut matched = false;
            for (heading, editors) in [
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
                let visible = editors
                    .iter()
                    .copied()
                    .filter(|editor| {
                        list_ui::matches_search(
                            &format!(
                                "{} {} {}",
                                editor_title(*editor),
                                editor.label(),
                                editor_description(*editor)
                            ),
                            &self.home_query,
                        )
                    })
                    .collect::<Vec<_>>();
                if visible.is_empty() {
                    continue;
                }
                matched = true;
                ui.add_space(8.0);
                ui.strong(heading);
                for editor in visible {
                    matches.push(editor);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_sized([190.0, 30.0], egui::Button::new(editor_title(editor)))
                            .clicked()
                        {
                            chosen = Some(editor);
                        }
                        ui.label(editor_description(editor));
                    });
                }
            }
            if !matched {
                ui.label("検索に一致するツールがありません。");
                if ui.button("検索をクリア").clicked() {
                    self.home_query.clear();
                    self.focus_home_search = true;
                }
            }
        });
        if search.enter
            && let [only] = matches.as_slice()
        {
            chosen = Some(*only);
        }
        if let Some(editor) = chosen {
            self.change_editor(editor);
        }
    }
}
