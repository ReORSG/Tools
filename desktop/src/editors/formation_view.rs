use eframe::egui;
use tools_core::formation;
use tools_desktop::Document;

#[derive(Default)]
pub struct FormationEditor {
    selected: usize,
    source: Option<u8>,
    search: String,
    focus_search: bool,
    copied_effect: Option<serde_json::Value>,
    draft: Option<Draft>,
    filtered: Vec<usize>,
    filter_dirty: bool,
}

struct Draft {
    root: std::path::PathBuf,
    file: String,
    text: String,
    rows: serde_json::Value,
}

impl FormationEditor {
    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let mut draft = match self.draft.take() {
            Some(draft)
                if draft.root == document.root()
                    && draft.file == document.file
                    && draft.text == document.text =>
            {
                draft
            }
            _ => match formation::editor_import_draft(&document.text)
                .and_then(|rows| serde_json::to_value(rows).map_err(|error| error.to_string()))
            {
                Ok(rows) => {
                    self.filter_dirty = true;
                    Draft {
                        root: document.root().to_owned(),
                        file: document.file.clone(),
                        text: document.text.clone(),
                        rows,
                    }
                }
                Err(error) => {
                    ui.label(error);
                    return;
                }
            },
        };
        let rows = &mut draft.rows;
        self.selected = self.selected.min(rows.as_array().unwrap().len() - 1);
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let list_width = (rect.width() * 0.33).max(340.0).min(rect.width() * 0.45);
        let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(list_width, rect.height()));
        let right_rect =
            egui::Rect::from_min_max(egui::pos2(left_rect.right() + 10.0, rect.top()), rect.max);
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("formation-list")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("formation-detail")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        let (mut changed, selected_visible) = self.list(&mut left, rows, status);
        if selected_visible {
            changed |= egui::ScrollArea::vertical()
                .id_salt("formation-detail-scroll")
                .show(&mut right, |ui| self.detail(ui, rows, status))
                .inner;
        } else {
            right.label("検索条件に一致する編成がありません。");
        }
        if changed {
            if !apply_rows(document, rows.clone(), status) {
                return;
            }
            draft.text.clone_from(&document.text);
        }
        self.draft = Some(draft);
    }

    fn update_filter(&mut self, formations: &[serde_json::Value]) {
        self.filtered.clear();
        self.filter_dirty = false;
        let query = crate::list_ui::SearchQuery::new(&self.search);
        if query.is_empty() {
            self.filtered.extend(0..formations.len());
            return;
        }
        for (index, row) in formations.iter().enumerate() {
            if query.matches(&format!(
                "{} {} {}",
                index + 1,
                row["name"].as_str().unwrap_or_default(),
                row["description"].as_str().unwrap_or_default()
            )) {
                self.filtered.push(index);
            }
        }
    }

    fn list(
        &mut self,
        ui: &mut egui::Ui,
        rows: &mut serde_json::Value,
        status: &mut String,
    ) -> (bool, bool) {
        let formations = rows.as_array_mut().unwrap();
        let mut changed = false;
        ui.strong(format!("編成一覧 {}件", formations.len()));
        let search = crate::list_ui::search(
            ui,
            "formation-search",
            &mut self.search,
            "編成名・ID・説明を検索",
            std::mem::take(&mut self.focus_search),
            true,
        );
        if self.filter_dirty || search.changed {
            self.update_filter(formations);
        }
        let mut selected_visible = self.filtered.binary_search(&self.selected).is_ok();
        if (search.enter || !selected_visible)
            && let Some(&index) = self.filtered.first()
        {
            self.selected = index;
            self.source = None;
            selected_visible = true;
        }
        let unfiltered = self.search.trim().is_empty();
        let new_shortcut = !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::N));
        ui.horizontal_wrapped(|ui| {
            if ui.button("新規").clicked() || new_shortcut {let id=formations.len()+1;formations.push(serde_json::json!({"id":id,"name":format!("フォーメーション {id}"),"description":"","positions":[]}));self.selected=id-1;self.source=None;self.search.clear();changed=true;}
            if ui.add_enabled(selected_visible, egui::Button::new("複製")).clicked() {
                let mut copy = formations[self.selected].clone();
                copy["name"] = duplicate_name(copy["name"].as_str().unwrap_or_default()).into();
                copy["id"] = (formations.len() + 1).into();
                formations.push(copy);
                self.selected = formations.len() - 1;
                self.source = None;
                self.search.clear();
                changed = true;
            }
            if ui.add_enabled(selected_visible && formations.len()>1,egui::Button::new("削除")).clicked()&&rfd::MessageDialog::new().set_title("編成削除").set_description("選択中の編成を削除しますか？").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{formations.remove(self.selected);self.selected=self.selected.min(formations.len()-1);self.source=None;changed=true;}
        });
        ui.horizontal_wrapped(|ui| {
            for (label, target) in [
                ("上に移動", self.selected.checked_sub(1)),
                (
                    "下に移動",
                    (self.selected + 1 < formations.len()).then_some(self.selected + 1),
                ),
            ] {
                if ui
                    .add_enabled(unfiltered && target.is_some(), egui::Button::new(label))
                    .on_disabled_hover_text(if unfiltered {
                        "これ以上移動できません"
                    } else {
                        "検索を解除すると並べ替えられます"
                    })
                    .clicked()
                    && let Some(target) = target
                {
                    if let Err(error) = formation::reorder(formations, self.selected, target) {
                        *status = error;
                        return;
                    }
                    self.selected = target;
                    changed = true;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("CSV取込", |ui| {
                for (label, append) in [("追加", true), ("置き換え", false)] {
                    if ui.button(label).clicked() {
                        ui.close_menu();
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("CSV", &["csv"])
                            .pick_file()
                        {
                            match read_formations(&file) {
                                Ok(imported) => {
                                    if !append {
                                        formations.clear();
                                    }
                                    self.selected = formations.len();
                                    formations.extend(imported);
                                    self.source = None;
                                    self.search.clear();
                                    changed = true;
                                }
                                Err(error) => *status = error,
                            }
                        }
                    }
                }
            });
            if ui.button("CSVをコピー").clicked() {
                let result = serde_json::from_value::<Vec<formation::EditorFormation>>(
                    serde_json::json!(formations),
                )
                .map_err(|error| error.to_string())
                .and_then(|rows| formation::renumbered_csv(rows, false));
                match result {
                    Ok(csv) => {
                        ui.ctx().copy_text(csv);
                        *status = format!("編成{}件をCSVでコピーしました。", formations.len());
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if changed {
            self.update_filter(formations);
            if self.filtered.binary_search(&self.selected).is_err()
                && let Some(&index) = self.filtered.first()
            {
                self.selected = index;
                self.source = None;
            }
        }
        let filtered = &self.filtered;
        selected_visible = !filtered.is_empty();
        ui.label(format!("表示 {} / {}件", filtered.len(), formations.len()));
        let mut reorder = None;
        let mut scroll = egui::ScrollArea::vertical().id_salt("formation-rows");
        if changed || search.enter {
            if let Ok(index) = filtered.binary_search(&self.selected) {
                // Scroll offset = selected row index × row pitch.
                scroll = scroll
                    .vertical_scroll_offset(index as f32 * (48.0 + ui.spacing().item_spacing.y));
            }
        } else if search.changed {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, 48.0, filtered.len(), |ui, range| {
            for &index in &filtered[range] {
                let row = &formations[index];
                let label = format!("{} {}", index + 1, row["name"].as_str().unwrap_or_default());
                let response = ui
                    .horizontal(|ui| {
                        let board = mini_board(ui, row);
                        let label = ui
                            .add_sized(
                                [ui.available_width(), 48.0],
                                egui::Button::new(&label)
                                    .selected(self.selected == index)
                                    .sense(if unfiltered {
                                        egui::Sense::click_and_drag()
                                    } else {
                                        egui::Sense::click()
                                    })
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .on_hover_text(&label);
                        board.union(label)
                    })
                    .inner;
                if unfiltered {
                    response.dnd_set_drag_payload(index);
                }
                if unfiltered
                    && let Some(source) = response.dnd_release_payload::<usize>()
                    && *source != index
                {
                    reorder = Some((*source, index));
                }
                if response.clicked() {
                    self.selected = index;
                    self.source = row["positions"]
                        .as_array()
                        .and_then(|positions| positions.first())
                        .and_then(|position| position["grid"].as_u64())
                        .map(|grid| grid as u8);
                }
            }
        });
        if let Some((source, target)) = reorder {
            let moved = formations.remove(source);
            formations.insert(target, moved);
            self.selected = target;
            self.filter_dirty = true;
            changed = true;
        }
        (changed, selected_visible)
    }

    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        rows: &mut serde_json::Value,
        status: &mut String,
    ) -> bool {
        let row = &mut rows[self.selected];
        let mut changed = false;
        ui.strong(format!("編成 {}", self.selected + 1));
        if edit_metadata(ui, row) {
            self.filter_dirty = !self.search.trim().is_empty();
            changed = true;
        }
        ui.separator();
        let slots = row["positions"].as_array().unwrap().clone();
        let count = slots.len();
        if self.source.is_none_or(|grid| {
            !slots
                .iter()
                .any(|position| position["grid"].as_u64() == Some(u64::from(grid)))
        }) {
            self.source = slots
                .first()
                .and_then(|position| position["grid"].as_u64())
                .map(|grid| grid as u8);
        }
        let mut paste = None;
        let mut add = None;
        let mut movement = None;
        let mut remove = self.source.is_some()
            && !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
        ui.columns(2, |panels| {
            panels[0].vertical(|ui| {
                ui.strong(format!("配置 {count} / 5"));
                ui.weak("空きマスをクリックで追加・ドラッグで移動・右クリックで効果を編集");
                let size = ((ui.available_width() - 16.0) / 3.0).clamp(35.0, 100.0);
                egui::Grid::new("formation-board").show(ui, |ui| {
                    for row in [[9, 8, 7], [6, 5, 4], [3, 2, 1]] {
                        for grid in row {
                            let position = slots.iter().find(|position| {
                                position["grid"].as_u64() == Some(u64::from(grid))
                            });
                            let occupied = position.is_some();
                            let summary =
                                position.map_or_else(|| "空き".to_owned(), effect_summary);
                            let response = ui.add_sized(
                                [size, size],
                                egui::Button::new(format!("{grid}\n{summary}"))
                                    .selected(self.source == Some(grid))
                                    .fill(if occupied {
                                        ui.visuals().selection.bg_fill.gamma_multiply(0.7)
                                    } else {
                                        ui.visuals().widgets.inactive.bg_fill
                                    })
                                    .sense(egui::Sense::click_and_drag()),
                            );
                            let response =
                                response.on_hover_text(format!("マス {grid}  {summary}"));
                            if occupied {
                                response.dnd_set_drag_payload(grid);
                            }
                            if let Some(source) = response.dnd_release_payload::<u8>()
                                && *source != grid
                            {
                                movement = Some((*source, grid));
                            }
                            if response.clicked() {
                                if occupied {
                                    self.source = Some(grid);
                                } else if count < 5 {
                                    add = Some(grid);
                                } else {
                                    *status = "配置できるのは5マスまでです。".into();
                                }
                            }
                            response.context_menu(|ui| {
                                if let Some(position) = position
                                    && ui.button("効果をコピー").clicked()
                                {
                                    self.copied_effect = Some(position.clone());
                                    *status = format!("マス {grid} の効果をコピーしました。");
                                    ui.close_menu();
                                }
                                let can_paste =
                                    self.copied_effect.is_some() && (occupied || count < 5);
                                let label = if occupied {
                                    "効果を貼り付け"
                                } else {
                                    "効果を貼り付けて配置"
                                };
                                if ui
                                    .add_enabled(can_paste, egui::Button::new(label))
                                    .on_disabled_hover_text(if self.copied_effect.is_none() {
                                        "先に配置済みマスの効果をコピーしてください"
                                    } else {
                                        "配置できるのは5マスまでです"
                                    })
                                    .clicked()
                                {
                                    paste = Some(grid);
                                    ui.close_menu();
                                }
                                if occupied && ui.button("配置解除").clicked() {
                                    self.source = Some(grid);
                                    remove = true;
                                    ui.close_menu();
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for position in &slots {
                        let grid = position["grid"].as_u64().unwrap_or_default() as u8;
                        ui.selectable_value(&mut self.source, Some(grid), format!("マス {grid}"));
                    }
                });
                ui.label("クリックで追加・ドラッグで移動／交換");
            });
            panels[1].vertical(|ui| {
                ui.strong("配置効果");
                if let Some(source) = self.source {
                    if let Some(position) = row["positions"].as_array_mut().and_then(|positions| {
                        positions
                            .iter_mut()
                            .find(|position| position["grid"].as_u64() == Some(u64::from(source)))
                    }) {
                        ui.label(format!("選択中のマス {source}"));
                        let mut target = source;
                        egui::ComboBox::from_id_salt("formation-position-destination")
                            .selected_text(format!("マス {source}"))
                            .show_ui(ui, |ui| {
                                for grid in 1..=9 {
                                    ui.selectable_value(&mut target, grid, format!("マス {grid}"));
                                }
                            });
                        if target != source {
                            movement = Some((source, target));
                        }
                        changed |= ui
                            .push_id((self.selected, source), |ui| {
                                effect_fields(ui, position, source)
                            })
                            .inner;
                        if let Ok(effect) =
                            serde_json::from_value::<formation::EditorEffect>(position.clone())
                            && let Ok(code) = effect.encode()
                        {
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(&code);
                                if ui.button("コードをコピー").clicked() {
                                    ui.ctx().copy_text(code);
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("効果をコピー").clicked() {
                                self.copied_effect = Some(position.clone());
                                *status = format!("マス {source} の効果をコピーしました。");
                            }
                            if ui
                                .add_enabled(
                                    self.copied_effect.is_some(),
                                    egui::Button::new("貼り付け"),
                                )
                                .clicked()
                                && let Some(effect) = &self.copied_effect
                            {
                                *position = effect.clone();
                                position["grid"] = serde_json::json!(source);
                                changed = true;
                            }
                            if ui.button("効果なし").clicked() {
                                *position = default_position(source);
                                changed = true;
                            }
                            if ui.button("配置解除").clicked() {
                                remove = true;
                            }
                        });
                    }
                } else {
                    ui.label("マスを選択すると効果を編集できます。");
                }
            });
        });
        if let Some(grid) = paste
            && let Some(mut effect) = self.copied_effect.clone()
            && let Some(positions) = row["positions"].as_array_mut()
        {
            effect["grid"] = grid.into();
            if let Some(existing) = positions
                .iter_mut()
                .find(|position| position["grid"] == grid)
            {
                *existing = effect;
            } else {
                positions.push(effect);
            }
            self.source = Some(grid);
            *status = format!("マス {grid} に効果を貼り付けました。");
            changed = true;
        }
        if let Some(grid) = add {
            row["positions"]
                .as_array_mut()
                .unwrap()
                .push(default_position(grid));
            self.source = Some(grid);
            changed = true;
        }
        if let Some((source, target)) = movement {
            match serde_json::from_value::<formation::EditorFormation>(row.clone())
                .map_err(|e| e.to_string())
                .and_then(|value| formation::editor_move(value, source, target))
            {
                Ok(result) => {
                    *row = result["formation"].clone();
                    self.source = Some(target);
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        if let Some(source) = self.source
            && remove
        {
            row["positions"]
                .as_array_mut()
                .unwrap()
                .retain(|position| position["grid"].as_u64() != Some(u64::from(source)));
            self.source = None;
            changed = true;
        }
        changed
    }
}
fn edit_metadata(ui: &mut egui::Ui, row: &mut serde_json::Value) -> bool {
    let original = row["name"].as_str().unwrap_or_default();
    let separator = formation::NAME_SEPARATOR;
    let (base, number) = original.rsplit_once(separator).unwrap_or((original, ""));
    let (mut base, mut number) = (base.to_owned(), number.to_owned());
    let name_changed = ui
        .horizontal_wrapped(|ui| {
            ui.label("名前");
            let base = ui.add(
                egui::TextEdit::singleline(&mut base)
                    .id_salt("formation-name-base")
                    .desired_width((ui.available_width() - 155.0).max(64.0)),
            );
            ui.label(separator);
            let number = ui.add(
                egui::TextEdit::singleline(&mut number)
                    .id_salt("formation-name-number")
                    .desired_width(64.0)
                    .hint_text("数字"),
            );
            base.changed() || number.changed()
        })
        .inner;
    let name = if name_changed {
        format!("{base}{separator}{number}")
    } else {
        original.to_owned()
    };
    let mut changed = false;
    let length = name.encode_utf16().count();
    if length > 20 {
        ui.colored_label(
            ui.visuals().error_fg_color,
            "編成名は全体で20文字以内です（UTF-16単位）。",
        );
    } else if name_changed {
        row["name"] = name.clone().into();
        changed = true;
    }
    if let Err(error) = formation::validate_name(&name) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    let mut description = row["description"].as_str().unwrap_or_default().to_owned();
    ui.horizontal(|ui| {
        ui.label("説明");
        if ui
            .add(
                egui::TextEdit::multiline(&mut description)
                    .id_salt("formation-description")
                    .desired_width(ui.available_width())
                    .desired_rows(2)
                    .char_limit(256),
            )
            .changed()
        {
            row["description"] = description.into();
            changed = true;
        }
    });
    changed
}

fn duplicate_name(name: &str) -> String {
    let (base, suffix) = name
        .rmatch_indices(formation::NAME_SEPARATOR)
        .next()
        .map_or((name, ""), |(index, _)| name.split_at(index));
    let copy = " のコピー";
    let available =
        20usize.saturating_sub((copy.encode_utf16().count()) + suffix.encode_utf16().count());
    if available == 0 {
        return name.to_owned();
    }
    let mut used = 0;
    let prefix: String = base
        .chars()
        .take_while(|character| {
            used += character.len_utf16();
            used <= available
        })
        .collect();
    if prefix.trim().is_empty() {
        return name.to_owned();
    }
    format!("{prefix}{copy}{suffix}")
}

fn read_formations(file: &std::path::Path) -> Result<Vec<serde_json::Value>, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .map_err(|error| error.to_string())?
        .take(formation::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    let text = tools_core::csv::decode(&bytes, true, formation::MAX_BYTES)?;
    let rows = formation::editor_import(&text)?;
    serde_json::to_value(rows)
        .map_err(|error| error.to_string())?
        .as_array()
        .cloned()
        .ok_or_else(|| "編成CSVを読み込めませんでした。".into())
}
fn mini_board(ui: &mut egui::Ui, row: &serde_json::Value) -> egui::Response {
    let occupied = row["positions"].as_array().unwrap();
    let (response, painter) =
        ui.allocate_painter(egui::vec2(44.0, 44.0), egui::Sense::click_and_drag());
    for (index, grid) in [9, 8, 7, 6, 5, 4, 3, 2, 1].into_iter().enumerate() {
        let filled = occupied
            .iter()
            .any(|position| position["grid"].as_u64() == Some(grid));
        let top_left =
            response.rect.min + egui::vec2((index % 3) as f32 * 15.0, (index / 3) as f32 * 15.0);
        let rect = egui::Rect::from_min_size(top_left, egui::vec2(14.0, 14.0));
        painter.rect_filled(
            rect,
            2.0,
            if filled {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.inactive.bg_fill
            },
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            grid.to_string(),
            egui::FontId::proportional(10.0),
            ui.visuals().text_color(),
        );
    }
    response
}
fn effect_summary(position: &serde_json::Value) -> String {
    let effects = [
        ("attack_correction", "攻"),
        ("defense_correction", "防"),
        ("speed_correction", "速"),
        ("skill_activation_correction", "発"),
        ("skill_power_correction", "威"),
    ];
    let labels = effects
        .into_iter()
        .filter_map(|(key, label)| {
            let value = position[key].as_i64().unwrap_or(0);
            (value != 0).then(|| format!("{label}{value:+}"))
        })
        .collect::<Vec<_>>();
    if labels.is_empty() {
        "配置済み".into()
    } else {
        labels.join(" ")
    }
}
fn default_position(grid: u8) -> serde_json::Value {
    serde_json::json!({"grid":grid,"enabled":false,"scope":"BATTLE","condition_id":0,"attack_correction":0,"defense_correction":0,"speed_correction":0,"skill_activation_correction":0,"skill_power_correction":0})
}
fn effect_fields(ui: &mut egui::Ui, position: &mut serde_json::Value, grid: u8) -> bool {
    let mut enabled = position["enabled"] == true;
    let mut changed = ui.checkbox(&mut enabled, "補正効果を有効にする").changed();
    if changed {
        if !enabled {
            *position = default_position(grid);
        } else {
            position["enabled"] = serde_json::json!(true);
        }
    }
    if !enabled {
        return changed;
    }
    let mut scope = position["scope"].as_str().unwrap_or("BATTLE").to_owned();
    egui::ComboBox::from_id_salt("scope")
        .selected_text(match scope.as_str() {
            "CB" => "CB時のみ",
            "BOTH" => "戦闘中・CB時",
            _ => "戦闘中のみ",
        })
        .show_ui(ui, |ui| {
            for (value, label) in [
                ("BATTLE", "戦闘中のみ"),
                ("CB", "CB時のみ"),
                ("BOTH", "戦闘中・CB時"),
            ] {
                changed |= ui
                    .selectable_value(&mut scope, value.into(), label)
                    .changed();
            }
        });
    position["scope"] = serde_json::json!(scope);
    let mut condition = position["condition_id"].as_u64().unwrap_or(0) as usize;
    let conditions = ["全属性", "斬属性", "突属性", "打属性", "遠属性"];
    egui::ComboBox::from_id_salt("condition")
        .selected_text(conditions[condition.min(4)])
        .show_ui(ui, |ui| {
            for (index, label) in conditions.iter().enumerate() {
                changed |= ui.selectable_value(&mut condition, index, *label).changed();
            }
        });
    position["condition_id"] = serde_json::json!(condition);
    egui::Grid::new("formation-effect-values").show(ui, |ui| {
        for (key, label) in [
            ("attack_correction", "攻撃"),
            ("defense_correction", "防御"),
            ("speed_correction", "速度"),
            ("skill_activation_correction", "スキル発動率"),
            ("skill_power_correction", "スキル威力"),
        ] {
            ui.label(label);
            let value = position[key].as_i64().unwrap_or(0);
            let direction_id = ui.id().with(key);
            let mut down = if value == 0 {
                ui.data(|data| data.get_temp::<bool>(direction_id))
                    .unwrap_or(false)
            } else {
                value < 0
            };
            egui::ComboBox::from_id_salt(key)
                .width(64.0)
                .selected_text(if down { "下降" } else { "上昇" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut down, false, "上昇");
                    ui.selectable_value(&mut down, true, "下降");
                });
            ui.data_mut(|data| data.insert_temp(direction_id, down));
            let mut amount = value.abs();
            crate::widgets::numeric_input::drag(ui, &mut amount, |field| field.range(0..=10));
            // The CSV effect stores the level with its selected direction as a signed integer.
            let updated = if down { -amount } else { amount };
            if updated != value {
                position[key] = serde_json::json!(updated);
                changed = true;
            }
            ui.end_row();
        }
    });
    changed
}
fn apply_rows(document: &mut Document, rows: serde_json::Value, status: &mut String) -> bool {
    let result = serde_json::from_value::<Vec<formation::EditorFormation>>(rows)
        .map_err(|e| e.to_string())
        .and_then(|rows| formation::renumbered_csv(rows, true));
    match result {
        Ok(text) => {
            document.text = text;
            status.clear();
            true
        }
        Err(error) => {
            *status = error;
            false
        }
    }
}
