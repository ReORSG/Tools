use super::*;
impl MasterEditor {
    pub(super) fn table(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        cache: &mut MasterRows,
        status: &mut String,
    ) -> bool {
        let (mut changed, mut reveal) = self.row_controls(ui, document, columns, cache, status);
        reveal |= std::mem::take(&mut self.reveal_selection);
        let search = crate::list_ui::search(
            ui,
            "master-table-search",
            &mut self.search,
            "ID・名前・効果を検索",
            std::mem::take(&mut self.focus_search),
            true,
        );
        let filtered = cache.filtered(&self.search);
        if (search.enter || search.changed && !filtered.contains(&self.selected))
            && let Some(&index) = filtered.first()
        {
            self.selected = index;
            reveal = true;
        }
        ui.label(format!("表示 {} / {}件", filtered.len(), cache.rows.len()));
        if (self.search.trim().is_empty() || filtered.contains(&self.selected))
            && let Some(row) = cache.rows.get(self.selected)
        {
            self.show_row_icon(ui, document, columns, row);
        }
        let row_height = 30.0;
        let character = document.editor == Editor::Character;
        egui::ScrollArea::horizontal()
            .id_salt("master-table-x")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([64.0, row_height], egui::Label::new("行"));
                    if super::preview::icon_column(document.editor).is_some() {
                        ui.add_sized([40.0, row_height], egui::Label::new("Icon"));
                    }
                    if character {
                        ui.add_sized([96.0, row_height], egui::Label::new("charaNo"));
                        ui.add_sized([180.0, row_height], egui::Label::new("キャラクター名"));
                    }
                    for column in columns {
                        ui.add_sized(
                            [table_column_width(column), row_height],
                            egui::Label::new(*column),
                        );
                    }
                });
                ui.separator();
                let mut scroll = egui::ScrollArea::vertical().id_salt("master-table-y");
                if search.changed {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                if reveal
                    && let Some(position) =
                        filtered.iter().position(|index| *index == self.selected)
                {
                    scroll = scroll.vertical_scroll_offset(
                        position as f32 * (row_height + ui.spacing().item_spacing.y),
                    );
                }
                scroll.show_rows(ui, row_height, filtered.len(), |ui, range| {
                    for position in range {
                        let index = filtered[position];
                        if self.table_row(ui, document, columns, cache, index, row_height) {
                            cache.refresh_range(document, &mut self.collections, index..index + 1);
                            changed = true;
                        }
                    }
                });
            });
        changed
    }

    fn table_row(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        cache: &mut MasterRows,
        index: usize,
        row_height: f32,
    ) -> bool {
        let mut changed = false;
        let character = document.editor == Editor::Character;
        ui.push_id(index, |ui| {
            ui.horizontal(|ui| {
                let row_button = ui
                    .add_sized(
                        [64.0, row_height],
                        egui::Button::new((index + 1).to_string()).selected(self.selected == index),
                    )
                    .on_hover_text("ダブルクリックで詳細編集");
                if row_button.clicked() {
                    self.selected = index;
                }
                if row_button.double_clicked() {
                    self.table_view = false;
                    self.reveal_selection = true;
                }
                self.show_icon_thumbnail(ui, document, columns, &cache.rows[index], row_height);
                if character {
                    ui.add_sized(
                        [96.0, row_height],
                        egui::Label::new(self.chara_no_label(&cache.rows[index][0])).truncate(),
                    );
                    let name = cache.labels[index]
                        .split_once(' ')
                        .map_or("", |(_, name)| name);
                    ui.add_sized([180.0, row_height], egui::Label::new(name).truncate());
                }
                for (column, cell) in columns.iter().zip(&mut cache.rows[index]) {
                    if cell.contains(['\r', '\n']) {
                        let response = ui
                            .add_sized(
                                [table_column_width(column), row_height],
                                egui::Label::new(cell.lines().next().unwrap_or_default())
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text("改行を含むセルはダブルクリックで詳細編集");
                        if response.clicked() {
                            self.selected = index;
                        }
                        if response.double_clicked() {
                            self.table_view = false;
                            self.reveal_selection = true;
                        }
                        continue;
                    }
                    let (response, committed) = ui
                        .push_id(column, |ui| {
                            ui.add_enabled_ui(document.writable(), |ui| {
                                if numeric_column(document.editor, column) {
                                    let edit = ui
                                        .allocate_ui_with_layout(
                                            egui::vec2(table_column_width(column), row_height),
                                            egui::Layout::centered_and_justified(
                                                ui.layout().main_dir(),
                                            ),
                                            |ui| {
                                                crate::widgets::numeric_input::deferred_text(
                                                    ui,
                                                    cell,
                                                    crate::widgets::numeric_input::Step::Unsigned,
                                                    |field| field,
                                                )
                                            },
                                        )
                                        .inner;
                                    let changed = edit.changed();
                                    (edit.response, changed)
                                } else {
                                    let edit = egui::TextEdit::singleline(cell);
                                    let response = ui
                                        .add_sized([table_column_width(column), row_height], edit);
                                    let changed = response.changed();
                                    (response, changed)
                                }
                            })
                            .inner
                        })
                        .inner;
                    changed |= committed;
                    if response.has_focus() || response.clicked() {
                        self.selected = index;
                    }
                    if response.hovered() && !cell.is_empty() {
                        response.on_hover_text(cell.as_str());
                    }
                }
            });
        });
        changed
    }
}
fn table_column_width(column: &str) -> f32 {
    match column {
        "Description" => 320.0,
        "Name" => 180.0,
        "MainEffect" | "SubEffect" | "Effect" | "Condition" | "Target" => 240.0,
        "IconFileName" => 220.0,
        _ => 120.0,
    }
}
