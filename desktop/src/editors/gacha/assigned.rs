use super::character_id;
use eframe::egui;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use tools_core::gacha::{CandidateAction, RARITIES};

#[derive(Default)]
pub(super) struct Assigned {
    pub(super) search: String,
    selected: BTreeSet<u32>,
    reset_scroll: bool,
    filtered: Vec<usize>,
    visible_ids: BTreeSet<u32>,
    valid: bool,
    transfer: Option<(&'static str, BTreeSet<u32>)>,
}

impl Assigned {
    pub(super) fn invalidate(&mut self) {
        self.valid = false;
    }

    pub(super) fn reset_selection(&mut self) {
        self.invalidate();
        self.selected.clear();
        self.reset_scroll = true;
    }

    pub(super) fn apply_transfer(
        &mut self,
        table: &mut Value,
        from: &str,
    ) -> Result<Option<String>, String> {
        let Some((to, ids)) = self.transfer.take() else {
            return Ok(None);
        };
        let source = table[from].as_array().ok_or("移動元が不正です。")?;
        let destination = table[to].as_array().ok_or("移動先が不正です。")?;
        let matches = |row: &Value| character_id(row).is_some_and(|id| ids.contains(&id));
        if destination.iter().any(matches) {
            return Err(format!("{to} に同じIDが登録されています。"));
        }
        let moved: Vec<_> = source.iter().filter(|row| matches(row)).cloned().collect();
        if moved.len() != ids.len() {
            return Err("移動する候補のIDが重複しています。".into());
        }
        let mut updated = destination.clone();
        updated.extend(moved);
        table[from]
            .as_array_mut()
            .ok_or("移動元が不正です。")?
            .retain(|row| !matches(row));
        table[to] = Value::Array(updated);
        self.selected.retain(|id| !ids.contains(id));
        Ok(Some(format!(
            "{from} から {to} に{}件移動しました。",
            ids.len()
        )))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        rarity: &str,
        rows: &mut Vec<Value>,
        labels: &BTreeMap<u32, String>,
        autofocus: bool,
    ) -> bool {
        if !self.valid && !self.selected.is_empty() {
            let present: BTreeSet<_> = rows.iter().filter_map(character_id).collect();
            self.selected.retain(|id| present.contains(id));
        }
        let search = crate::list_ui::search(
            ui,
            "gacha-assigned-search",
            &mut self.search,
            "登録済みのID・名前を全レアリティから検索",
            autofocus,
            false,
        );
        if search.changed || !self.valid {
            let query = crate::list_ui::SearchQuery::new(&self.search);
            self.filtered.clear();
            self.visible_ids.clear();
            for (index, row) in rows.iter().enumerate() {
                let id = character_id(row);
                if query.is_empty()
                    || id.and_then(|id| labels.get(&id)).map_or_else(
                        || query.matches(&row.to_string()),
                        |label| query.matches(label),
                    )
                {
                    self.filtered.push(index);
                    if let Some(id) = id {
                        self.visible_ids.insert(id);
                    }
                }
            }
            self.valid = true;
        }
        let filtered = &self.filtered;
        let visible_ids = &self.visible_ids;
        let mut remove_selected = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("表示 {} / {}件", filtered.len(), rows.len()));
            if ui
                .add_enabled(!filtered.is_empty(), egui::Button::new("表示中を選択"))
                .clicked()
            {
                self.selected.extend(visible_ids.iter().copied());
            }
            if ui
                .add_enabled(!self.selected.is_empty(), egui::Button::new("選択解除"))
                .clicked()
            {
                self.selected.clear();
            }
            let selected_visible = self.selected.intersection(visible_ids).count();
            let hidden = self.selected.len() - selected_visible;
            if hidden != 0 {
                ui.weak(format!("検索対象外の選択 {hidden}件"));
            }
            if selected_visible > 0 {
                ui.menu_button(
                    format!("表示中の選択 {selected_visible}件を移動"),
                    |ui| {
                        for target in RARITIES {
                            if target != rarity && ui.button(format!("{target} へ移動")).clicked()
                            {
                                self.transfer = Some((
                                    target,
                                    self.selected.intersection(visible_ids).copied().collect(),
                                ));
                                ui.close_menu();
                            }
                        }
                    },
                );
            } else {
                ui.weak("行を選択して一括移動・削除");
            }
            remove_selected = ui
                .add_enabled(
                    selected_visible != 0,
                    egui::Button::new(format!("表示中の選択 {selected_visible}件を削除")),
                )
                .clicked();
        });
        if remove_selected {
            rows.retain(|row| {
                character_id(row)
                    .is_none_or(|id| !visible_ids.contains(&id) || !self.selected.contains(&id))
            });
            self.selected.retain(|id| !visible_ids.contains(id));
            return true;
        }
        if filtered.is_empty() {
            ui.label(if rows.is_empty() {
                "候補がありません。"
            } else {
                "検索に一致する候補がありません。"
            });
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("gacha-assigned")
            .auto_shrink([false, false]);
        if search.changed || std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let mut action = None;
        scroll.show_rows(ui, 28.0, filtered.len(), |ui, range| {
            for &index in &filtered[range] {
                let row = &rows[index];
                ui.push_id(index, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.set_min_height(28.0);
                        for (action_kind, label, enabled, help) in [
                            (CandidateAction::Remove, "削除", true, "この候補を削除"),
                            (
                                CandidateAction::Down,
                                "↓",
                                index + 1 < rows.len(),
                                "排出一覧の順序を下へ移動",
                            ),
                            (
                                CandidateAction::Up,
                                "↑",
                                index > 0,
                                "排出一覧の順序を上へ移動",
                            ),
                        ] {
                            if ui
                                .add_enabled(enabled, egui::Button::new(label))
                                .on_hover_text(help)
                                .clicked()
                            {
                                action = Some((action_kind, index));
                            }
                        }
                        let id = character_id(row);
                        let label = id
                            .and_then(|id| labels.get(&id))
                            .cloned()
                            .unwrap_or_else(|| row.to_string());
                        let selected = id.is_some_and(|id| self.selected.contains(&id));
                        if crate::list_ui::navigation_row(ui, &label, selected, &label).clicked()
                            && let Some(id) = id
                            && !self.selected.insert(id)
                        {
                            self.selected.remove(&id);
                        }
                    });
                });
            }
        });
        action.is_some_and(|(action, index)| action.apply(rows, index))
    }
}
