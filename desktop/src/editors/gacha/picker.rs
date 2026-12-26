use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Picker {
    available: Vec<u32>,
    filtered: Vec<u32>,
    chosen: BTreeSet<u32>,
    search: String,
    candidate: String,
    error: Option<String>,
    focus: bool,
}

impl Picker {
    pub(super) fn new(available: Vec<u32>) -> Self {
        Self {
            filtered: available.clone(),
            available,
            chosen: BTreeSet::new(),
            search: String::new(),
            candidate: String::new(),
            error: None,
            focus: true,
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        rarity: &str,
        labels: &BTreeMap<u32, String>,
        mut add: impl FnMut(Vec<String>) -> Result<(), String>,
    ) -> bool {
        let response =
            egui::Modal::new(egui::Id::new("gacha-candidate-picker-modal")).show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().screen_rect().width() - 48.0).clamp(1.0, 600.0));
                ui.heading(format!("{rarity} に候補を追加"));
                let search = crate::list_ui::search(
                    ui,
                    "gacha-candidate-search",
                    &mut self.search,
                    "未登録のID・名前を検索",
                    std::mem::take(&mut self.focus),
                    true,
                );
                if search.changed {
                    let query = crate::list_ui::SearchQuery::new(&self.search);
                    self.filtered = self
                        .available
                        .iter()
                        .copied()
                        .filter(|id| labels.get(id).is_some_and(|label| query.matches(label)))
                        .collect();
                }
                if search.enter
                    && let [id] = self.filtered.as_slice()
                {
                    self.chosen.insert(*id);
                }
                let mut cancel = false;
                let mut add_selected = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "表示 {} / {}件",
                        self.filtered.len(),
                        self.available.len()
                    ));
                    if ui
                        .add_enabled(!self.filtered.is_empty(), egui::Button::new("表示中を選択"))
                        .clicked()
                    {
                        self.chosen.extend(self.filtered.iter().copied());
                    }
                    if ui
                        .add_enabled(!self.chosen.is_empty(), egui::Button::new("選択解除"))
                        .clicked()
                    {
                        self.chosen.clear();
                    }
                    add_selected = ui
                        .add_enabled(
                            !self.chosen.is_empty(),
                            egui::Button::new(format!("{}件を追加", self.chosen.len())),
                        )
                        .clicked();
                    cancel = ui.button("キャンセル").clicked();
                });
                let typed = self.id_entry(ui);
                let candidates = if add_selected {
                    Some(self.chosen.iter().map(u32::to_string).collect())
                } else {
                    typed
                };
                if let Some(candidates) = candidates {
                    match add(candidates) {
                        Ok(()) => return true,
                        Err(error) => self.error = Some(error),
                    }
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if self.filtered.is_empty() {
                    ui.label(if self.available.is_empty() {
                        "追加できる候補がありません。"
                    } else {
                        "検索に一致する候補がありません。"
                    });
                }
                self.rows(ui, labels, search.changed);
                cancel
            });
        response.inner || response.should_close()
    }

    fn id_entry(&mut self, ui: &mut egui::Ui) -> Option<Vec<String>> {
        ui.horizontal(|ui| {
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.candidate)
                    .hint_text("IDを入力（カンマ・空白区切り）")
                    .desired_width((ui.available_width() - 96.0).max(1.0)),
            );
            let enter = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let enabled = !self.candidate.trim().is_empty();
            (ui.add_enabled(enabled, egui::Button::new("入力IDを追加"))
                .clicked()
                || enter && enabled)
                .then(|| {
                    self.candidate
                        .split(|character: char| character == ',' || character.is_whitespace())
                        .filter(|part| !part.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
        })
        .inner
    }

    fn rows(&mut self, ui: &mut egui::Ui, labels: &BTreeMap<u32, String>, reset: bool) {
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("gacha-candidate-picker")
            .max_height((ui.ctx().screen_rect().height() - 240.0).clamp(64.0, 380.0));
        if reset {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, 28.0, self.filtered.len(), |ui, range| {
            for id in &self.filtered[range] {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let label = labels.get(id).map_or("", String::as_str);
                    let selected = self.chosen.contains(id);
                    if crate::list_ui::navigation_row(ui, label, selected, label).clicked()
                        && !self.chosen.insert(*id)
                    {
                        self.chosen.remove(id);
                    }
                });
            }
        });
    }
}
