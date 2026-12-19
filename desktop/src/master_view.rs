use eframe::egui;
use serde_json::{Value, json};
use tools_desktop::{Document, Editor, master};

#[derive(Default)]
pub struct MasterEditor {
    selected: usize,
    table_view: bool,
    focus_search: bool,
    reveal_selection: bool,
    row_list: crate::list_ui::ListState,
    cache: Option<MasterRows>,
    search: String,
    identity: Option<(std::path::PathBuf, String)>,
    selections: Value,
    collections: Value,
    id_draft: Option<(String, u32, u32, u32)>,
    character_preview: crate::atlas_view::AtlasView,
    preview_identity: Option<(std::path::PathBuf, String)>,
    preview_error: String,
    icon_preview: Option<MasterIcon>,
    statistics: Option<Result<Value, String>>,
    sub_effect: String,
    tactic_target: String,
    tactic_effect: String,
    tactic_level: String,
}

struct MasterIcon {
    root: std::path::PathBuf,
    name: String,
    texture: Result<egui::TextureHandle, String>,
}

struct MasterRows {
    source: String,
    rows: Vec<Vec<String>>,
    keys: Vec<String>,
    labels: Vec<String>,
    search_text: Vec<String>,
    filtered: Option<(String, std::sync::Arc<[usize]>)>,
}

impl MasterRows {
    fn load(document: &Document, collections: &Value) -> Result<Self, String> {
        let mut data = Self {
            source: document.text.clone(),
            rows: master::rows(document.editor, document.text.as_bytes())?,
            keys: Vec::new(),
            labels: Vec::new(),
            search_text: Vec::new(),
            filtered: None,
        };
        data.refresh_labels(document.editor, collections);
        Ok(data)
    }

    fn refresh_labels(&mut self, editor: Editor, collections: &Value) {
        let ids = if editor == Editor::Character {
            self.rows
                .iter()
                .filter_map(|row| row[0].parse::<u32>().ok())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let names = tools_core::character::display_names(&ids, collections);
        self.keys.clear();
        self.labels.clear();
        self.search_text.clear();
        self.filtered = None;
        for (index, row) in self.rows.iter().enumerate() {
            let name = if editor == Editor::Character {
                names[&row[0]].as_str().unwrap_or_default()
            } else {
                row.get(1).map(String::as_str).unwrap_or_default()
            };
            let id = if row[0].is_empty() {
                "ID未設定"
            } else {
                &row[0]
            };
            self.keys.push(index.to_string());
            self.labels.push(format!("{id} {name}"));
            self.search_text
                .push(format!("{} {name}", row.join(" ")).to_lowercase());
        }
    }
    fn filtered(&mut self, query: &str) -> std::sync::Arc<[usize]> {
        if let Some((previous, indices)) = &self.filtered
            && previous == query
        {
            return indices.clone();
        }
        let query_words = crate::list_ui::SearchQuery::new(query);
        let indices: std::sync::Arc<[usize]> = self
            .search_text
            .iter()
            .enumerate()
            .filter(|(_, text)| query_words.matches_normalized(text))
            .map(|(index, _)| index)
            .collect();
        self.filtered = Some((query.to_owned(), indices.clone()));
        indices
    }
}

impl MasterEditor {
    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let Some(columns) = master::columns(document.editor) else {
            return;
        };
        self.load_catalogs(document, status);
        let mut cache = match self.cache.take() {
            Some(cache) if cache.source == document.text => cache,
            _ => match MasterRows::load(document, &self.collections) {
                Ok(cache) => {
                    self.statistics = None;
                    cache
                }
                Err(error) => {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                    return;
                }
            },
        };
        self.selected = self.selected.min(cache.rows.len().saturating_sub(1));
        let previous_view = self.table_view;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.table_view, false, "一覧・詳細");
            ui.selectable_value(&mut self.table_view, true, "表編集");
        });
        self.reveal_selection |= previous_view != self.table_view;
        let changed = if self.table_view {
            self.table(ui, document, columns, &mut cache, status)
        } else {
            self.list_and_detail(ui, document, columns, &mut cache, status)
        };
        if changed {
            self.statistics = None;
            match tools_core::csv::encode(
                columns,
                &cache.rows,
                false,
                false,
                tools_core::csv::MAX_BYTES,
            ) {
                Ok(text) => {
                    document.text = text;
                    cache.source.clone_from(&document.text);
                    cache.refresh_labels(document.editor, &self.collections);
                }
                Err(error) => {
                    *status = error;
                    return;
                }
            }
        }
        self.cache = Some(cache);
    }

    fn list_and_detail(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        cache: &mut MasterRows,
        status: &mut String,
    ) -> bool {
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let width = (rect.width() * 0.25).max(180.0).min(rect.width() * 0.40);
        let left_rect = egui::Rect::from_min_size(rect.min, egui::vec2(width, rect.height()));
        let right_rect =
            egui::Rect::from_min_max(egui::pos2(left_rect.right() + 8.0, rect.top()), rect.max);
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("master-list")
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        left.set_clip_rect(left_rect.intersect(ui.clip_rect()));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("master-detail")
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(right_rect.intersect(ui.clip_rect()));
        let mut changed = self.list(&mut left, document, columns, cache, status);
        if cache.filtered(&self.search).is_empty() {
            right.label("検索条件に一致する行がありません。");
            return changed;
        }
        changed |= egui::ScrollArea::vertical()
            .id_salt("master-detail-scroll")
            .show(&mut right, |ui| {
                self.detail(ui, document, columns, &mut cache.rows, status)
            })
            .inner;
        changed
    }

    fn load_catalogs(&mut self, document: &Document, status: &mut String) {
        let identity = (document.root().to_owned(), document.file.clone());
        if self.identity.as_ref() == Some(&identity) {
            return;
        }
        self.identity = Some(identity);
        self.selected = 0;
        self.search.clear();
        self.row_list = Default::default();
        self.cache = None;
        self.statistics = None;
        self.id_draft = None;
        self.collections = json!({});
        self.selections = Value::Null;
        if document.editor == Editor::Character {
            self.collections = master::character_collections(document.root());
        } else {
            self.refresh_metadata(document, status);
        }
    }

    pub fn refresh_metadata(&mut self, document: &Document, status: &mut String) {
        if document.editor != Editor::Character {
            match master::editor_metadata(document.root(), document.editor) {
                Ok(metadata) => self.selections = metadata,
                Err(error) => *status = error,
            }
        }
    }

    fn row_controls(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        cache: &mut MasterRows,
        status: &mut String,
    ) -> (bool, bool) {
        let mut changed = false;
        let mut reveal = false;
        let selected_visible = cache.search_text.get(self.selected).is_some_and(|text| {
            crate::list_ui::SearchQuery::new(&self.search).matches_normalized(text)
        });
        let rows = &mut cache.rows;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{}件", rows.len()));
            if selected_visible && let Some(row) = rows.get(self.selected) {
                ui.label(format!("選択: ID {}", row[0]));
            }
            if ui
                .add_enabled(document.writable(), egui::Button::new("行を追加"))
                .clicked()
            {
                match new_row(document.editor, columns, rows, &self.selections) {
                    Ok(row) => {
                        rows.push(row);
                        self.selected = rows.len() - 1;
                        self.search.clear();
                        self.id_draft = None;
                        changed = true;
                        reveal = true;
                    }
                    Err(error) => *status = error,
                }
            }
            if ui
                .add_enabled(
                    document.writable() && selected_visible,
                    egui::Button::new("行を複製"),
                )
                .clicked()
            {
                match new_row(document.editor, columns, rows, &self.selections) {
                    Ok(new) => {
                        let mut row = rows[self.selected].clone();
                        row[0].clone_from(&new[0]);
                        if document.editor == Editor::OfflineItem && !new[1].is_empty() {
                            row[1].clone_from(&new[1]);
                        }
                        rows.push(row);
                        self.selected = rows.len() - 1;
                        self.search.clear();
                        self.id_draft = None;
                        changed = true;
                        reveal = true;
                    }
                    Err(error) => *status = error,
                }
            }
            if ui
                .add_enabled(
                    document.writable() && selected_visible,
                    egui::Button::new("削除"),
                )
                .clicked()
                && rfd::MessageDialog::new()
                    .set_title("行の削除")
                    .set_description(format!(
                        "ID {} の行を削除しますか？",
                        rows[self.selected][0]
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                rows.remove(self.selected);
                self.selected = self.selected.min(rows.len().saturating_sub(1));
                changed = true;
                reveal = true;
            }
        });
        if changed {
            self.statistics = None;
            cache.refresh_labels(document.editor, &self.collections);
        }
        (changed, reveal)
    }

    fn list(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        cache: &mut MasterRows,
        status: &mut String,
    ) -> bool {
        let (changed, mut reveal) = self.row_controls(ui, document, columns, cache, status);
        reveal |= std::mem::take(&mut self.reveal_selection);
        let search = crate::list_ui::search(
            ui,
            "master-row-search",
            &mut self.search,
            "ID・名前・効果を検索",
            std::mem::take(&mut self.focus_search),
            true,
        );
        let filtered = cache.filtered(&self.search);
        if search.changed
            && !filtered.contains(&self.selected)
            && let Some(&index) = filtered.first()
        {
            self.selected = index;
            self.row_list = Default::default();
        }
        ui.label(format!("表示 {} / {}件", filtered.len(), cache.rows.len()));
        if let Some(key) = self.row_list.show_indexed(
            ui,
            filtered.len(),
            |position| {
                let index = filtered[position];
                crate::list_ui::Item {
                    key: &cache.keys[index],
                    label: &cache.labels[index],
                    tooltip: &cache.labels[index],
                }
            },
            cache.keys.get(self.selected).map(String::as_str),
            &search,
            crate::list_ui::Options {
                id: "master-rows",
                row_height: 26.0,
                max_height: None,
                select_on_move: true,
                reveal,
            },
        ) && let Ok(index) = key.parse::<usize>()
        {
            self.selected = index;
        }
        changed
    }

    fn table(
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
        if filtered.contains(&self.selected)
            && let Some(row) = cache.rows.get(self.selected)
            && let Some(index) = columns.iter().position(|column| *column == "IconID")
        {
            self.show_icon(ui, document, &row[index]);
        }
        let row_height = 30.0;
        let character = document.editor == Editor::Character;
        egui::ScrollArea::horizontal()
            .id_salt("master-table-x")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([64.0, row_height], egui::Label::new("行"));
                    if character {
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
                        changed |= self.table_row(ui, document, columns, cache, index, row_height);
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
                if character {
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
                    let response = ui
                        .push_id(column, |ui| {
                            ui.add_enabled_ui(document.writable(), |ui| {
                                let edit = egui::TextEdit::singleline(cell);
                                ui.add_sized([table_column_width(column), row_height], edit)
                            })
                            .inner
                        })
                        .inner;
                    changed |= response.changed();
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

    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        rows: &mut [Vec<String>],
        status: &mut String,
    ) -> bool {
        if document.editor == Editor::Character {
            if rows.get(self.selected).is_none() {
                ui.label("一覧から行を選択してください。");
                return false;
            }
            let mut changed = false;
            ui.columns(2, |panels| {
                let row = &mut rows[self.selected];
                egui::Grid::new("character-fields")
                    .num_columns(2)
                    .spacing([6.0, 3.0])
                    .show(&mut panels[0], |ui| {
                        for (column, cell) in columns.iter().zip(row.iter_mut()) {
                            ui.label(*column);
                            changed |= ui
                                .add_enabled_ui(document.writable(), |ui| {
                                    ui.set_max_width(140.0);
                                    field(ui, document.editor, column, cell, &Value::Null)
                                })
                                .inner;
                            ui.end_row();
                        }
                    });
                if changed {
                    self.statistics = None;
                }
                changed |= self.character_detail(&mut panels[0], document, rows, status);
                self.preview(&mut panels[1], document, &rows[self.selected][0], status);
            });
            return changed;
        }
        let Some(row) = rows.get_mut(self.selected) else {
            ui.label("一覧から行を選択するか、新しい行を追加してください。");
            return false;
        };
        ui.heading(format!("ID: {}", row[0]));
        let mut changed = false;
        if let Some(index) = columns.iter().position(|column| *column == "IconID") {
            self.show_icon(ui, document, &row[index]);
        }
        let choices = &self.selections["choices"];
        egui::Grid::new("master-fields")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for (column, cell) in columns.iter().zip(row.iter_mut()) {
                    ui.label(*column);
                    changed |= ui
                        .add_enabled_ui(document.writable(), |ui| {
                            field(ui, document.editor, column, cell, choices)
                        })
                        .inner;
                    ui.end_row();
                }
            });
        if document.editor == Editor::Skill {
            ui.horizontal_wrapped(|ui| {
                ui.label("追加効果");
                choose(
                    ui,
                    "sub-effect",
                    &mut self.sub_effect,
                    &options(choices, "SubEffect"),
                );
                if ui
                    .add_enabled(
                        document.writable() && !self.sub_effect.is_empty(),
                        egui::Button::new("追加"),
                    )
                    .clicked()
                {
                    if !row[4].is_empty() {
                        row[4].push('+');
                    }
                    row[4].push_str(&self.sub_effect);
                    changed = true;
                }
                if ui
                    .add_enabled(document.writable(), egui::Button::new("消去"))
                    .clicked()
                {
                    row[4].clear();
                    changed = true;
                }
            });
        }
        if document.editor == Editor::Tactics {
            ui.group(|ui| {
                ui.strong("複合効果を追加");
                ui.horizontal_wrapped(|ui| {
                    choose(
                        ui,
                        "tactics-target",
                        &mut self.tactic_target,
                        &options(choices, "Target"),
                    );
                    choose(
                        ui,
                        "tactics-effect",
                        &mut self.tactic_effect,
                        &options(choices, "Effect"),
                    );
                    choose(
                        ui,
                        "tactics-level",
                        &mut self.tactic_level,
                        &options(choices, "EffectLevel"),
                    );
                    if ui
                        .add_enabled(
                            document.writable()
                                && !self.tactic_target.is_empty()
                                && !self.tactic_effect.is_empty()
                                && !self.tactic_level.is_empty(),
                            egui::Button::new("追加"),
                        )
                        .clicked()
                    {
                        if row[4].is_empty() != row[7].is_empty() {
                            *status = "既存のTarget・Effectが不完全です。".into();
                        } else {
                            let existing = !row[4].is_empty();
                            for (column, value) in [
                                (4, &self.tactic_target),
                                (7, &self.tactic_effect),
                                (8, &self.tactic_level),
                            ] {
                                if existing {
                                    row[column].push('|');
                                } else {
                                    row[column].clear();
                                }
                                row[column].push_str(value);
                            }
                            changed = true;
                        }
                    }
                });
            });
        }
        changed
    }

    fn character_detail(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        rows: &mut [Vec<String>],
        status: &mut String,
    ) -> bool {
        let id = rows[self.selected][0].clone();
        if self.id_draft.as_ref().is_none_or(|draft| draft.0 != id) {
            let (variant, flag, base) = id
                .parse::<u32>()
                .ok()
                .and_then(|value| tools_core::character::character_id(value, None).ok())
                .unwrap_or((0, 0, 1000));
            self.id_draft = Some((id.clone(), variant, flag, base));
        }
        let (_, variant, flag, base) = self.id_draft.as_mut().unwrap();
        let mut apply = false;
        ui.collapsing("合成IDを組み立てる", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("BP違い識別");
                ui.add(egui::DragValue::new(variant).range(0..=99));
                egui::ComboBox::from_id_salt("character-flag")
                    .selected_text(["通常", "神技", "鬼謀"][(*flag).min(2) as usize])
                    .show_ui(ui, |ui| {
                        for (index, label) in ["通常", "神技", "鬼謀"].into_iter().enumerate()
                        {
                            ui.selectable_value(flag, index as u32, label);
                        }
                    });
                ui.label("基礎ID");
                ui.add(egui::DragValue::new(base).range(1000..=9999));
                apply = ui
                    .add_enabled(document.writable(), egui::Button::new("IDへ反映"))
                    .clicked();
            });
        });
        let mut changed = false;
        if apply {
            match tools_core::character::apply_id(
                &json!(&rows),
                self.selected,
                *variant,
                *flag,
                *base,
            ) {
                Ok(value) => {
                    let row = &value[self.selected];
                    rows[self.selected][0] = row[0].to_string();
                    if *variant != 0 {
                        rows[self.selected][2] = row[2].to_string();
                    }
                    changed = true;
                }
                Err(error) => *status = error,
            }
        }
        if changed {
            self.statistics = None;
        }
        ui.collapsing("BP別統計", |ui| {
            let stats = self
                .statistics
                .get_or_insert_with(|| tools_core::character::bp_statistics(&json!(rows)));
            show_statistics(ui, stats);
        });
        changed
    }

    fn show_icon(&mut self, ui: &mut egui::Ui, document: &Document, value: &str) {
        let Ok(id) = value.parse::<u32>() else {
            self.icon_preview = None;
            return;
        };
        let name = match document.editor {
            Editor::Skill => format!("skill_icon_{id:04}.png"),
            Editor::Tactics => format!("tactics_icon{id:05}_0.png"),
            _ => return,
        };
        let root = document.root();
        if self
            .icon_preview
            .as_ref()
            .is_none_or(|preview| preview.root != root || preview.name != name)
        {
            let texture = load_master_icon(ui.ctx(), root, &name);
            self.icon_preview = Some(MasterIcon {
                root: root.to_owned(),
                name,
                texture,
            });
        }
        if let Some(preview) = &self.icon_preview {
            ui.horizontal(|ui| {
                match &preview.texture {
                    Ok(texture) => {
                        ui.add(egui::Image::new(texture).max_size(egui::vec2(96.0, 96.0)));
                    }
                    Err(error) => {
                        ui.label(error).on_hover_text(&preview.name);
                    }
                }
                ui.label(&preview.name);
            });
        }
    }
    fn preview(&mut self, ui: &mut egui::Ui, document: &Document, id: &str, status: &mut String) {
        ui.separator();
        ui.strong("キャラクター素材プレビュー");
        let identity = (document.root().to_owned(), id.to_owned());
        let refresh = ui.button("素材を再読込").clicked();
        if refresh || self.preview_identity.as_ref() != Some(&identity) {
            self.character_preview = Default::default();
            self.preview_error.clear();
            self.preview_identity = Some(identity);
            let result = (|| -> Result<(), String> {
                let id = id.parse::<u32>().map_err(|_| "CharacterIDが不正です。")?;
                let file = format!("assets/memorial/json/collection/{id}.json");
                let bytes = tools_platform::read::read_at(
                    document.root(),
                    &file,
                    tools_platform::read::MAX_READ,
                )
                .map_err(|e| format!("{file}: {e}"))?;
                let record = tools_core::json::parse(&bytes, tools_platform::read::MAX_READ)?;
                let path = tools_core::character::preview_path(&record)?;
                self.character_preview.open(document.root(), &path)
            })();
            if let Err(error) = result {
                self.preview_error = error;
            }
        }
        if self.preview_error.is_empty() {
            self.character_preview.show(ui, document.root(), status);
        } else {
            ui.label(&self.preview_error);
        }
    }
}

fn options(metadata: &Value, column: &str) -> Vec<(String, String)> {
    metadata[column]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|v| (v.to_owned(), v.to_owned()))
        .collect()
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

fn load_master_icon(
    ctx: &egui::Context,
    root: &std::path::Path,
    name: &str,
) -> Result<egui::TextureHandle, String> {
    use scene_logic::asset::{AssetPath, ImageSource, PathUse};
    let names = crate::animation_view::asset_names(root)?;
    let paths = names.get(name).ok_or("アイコン素材が見つかりません")?;
    let [file] = paths.as_slice() else {
        return Err("同名のアイコン素材が複数あります".into());
    };
    let path = AssetPath::new(file, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
    let (pixels, _) = tools_desktop::scene::image(root, ImageSource::File { path, uv: None })?;
    Ok(ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
        egui::TextureOptions::LINEAR,
    ))
}
fn choose(ui: &mut egui::Ui, id: &str, cell: &mut String, values: &[(String, String)]) -> bool {
    let previous = cell.clone();
    let label = values
        .iter()
        .find(|(value, _)| value == cell)
        .map(|(_, label)| label.as_str())
        .unwrap_or(if cell.is_empty() {
            "選択してください"
        } else {
            cell
        });
    egui::ComboBox::from_id_salt(id)
        .selected_text(label)
        .width(ui.available_width().min(220.0))
        .show_ui(ui, |ui| {
            for (value, label) in values {
                ui.selectable_value(cell, value.clone(), label);
            }
        });
    previous != *cell
}
fn field(
    ui: &mut egui::Ui,
    editor: Editor,
    column: &str,
    cell: &mut String,
    metadata: &Value,
) -> bool {
    let values = match (editor, column) {
        (Editor::Character, "Attribute") | (Editor::Ability, "Attribute") => {
            let mut values = ["斬", "突", "打", "遠"]
                .into_iter()
                .enumerate()
                .map(|(index, label)| (index.to_string(), format!("{label} ({index})")))
                .collect::<Vec<_>>();
            if editor == Editor::Ability {
                values.insert(0, (String::new(), "全属性".into()));
            }
            values
        }
        (Editor::Character, "Speed") => tools_core::quest::SPEED_LABELS
            .iter()
            .enumerate()
            .map(|(index, label)| (index.to_string(), format!("{label} ({index})")))
            .collect(),
        (Editor::Skill, "MainEffectLevel" | "SubEffectLevel") => (0..=8)
            .map(|n| {
                (
                    n.to_string(),
                    if n == 0 {
                        "0（未検出）".into()
                    } else {
                        n.to_string()
                    },
                )
            })
            .collect(),
        (Editor::Skill, "ProbabilityLevel") => {
            (0..=5).map(|n| (n.to_string(), n.to_string())).collect()
        }
        (Editor::Ability, "EffectLevel") => {
            (0..=7).map(|n| (n.to_string(), n.to_string())).collect()
        }
        (Editor::Skill, "MainEffect")
        | (Editor::Ability, "Effect" | "Condition")
        | (Editor::Tactics, "LimitType" | "Talent") => options(metadata, column),
        _ => Vec::new(),
    };
    if !values.is_empty() {
        choose(ui, column, cell, &values)
    } else if column == "Description" {
        ui.add(
            egui::TextEdit::multiline(cell)
                .desired_width(ui.available_width())
                .desired_rows(4),
        )
        .changed()
    } else {
        ui.add(egui::TextEdit::singleline(cell).desired_width(ui.available_width().min(420.0)))
            .changed()
    }
}
fn new_row(
    editor: Editor,
    columns: &[&str],
    rows: &[Vec<String>],
    metadata: &Value,
) -> Result<Vec<String>, String> {
    let known = rows
        .iter()
        .filter_map(|row| row[0].parse::<u32>().ok())
        .collect::<std::collections::BTreeSet<_>>();
    let id = if editor == Editor::Character {
        (1001..=9999)
            .find(|value| !known.contains(value))
            .ok_or("通常の基礎IDに空きがありません。")?
    } else {
        let max = match editor {
            Editor::Tactics => u32::from(u16::MAX),
            Editor::Skill | Editor::Ability => u32::MAX - 1,
            _ => u32::MAX,
        };
        (1..=max)
            .find(|value| !known.contains(value))
            .ok_or("空きIDがありません。")?
    };
    let mut row = vec![String::new(); columns.len()];
    row[0] = id.to_string();
    if editor == Editor::Character {
        row[1..].fill("0".into());
        row[3] = "1".into();
    } else {
        for &index in match editor {
            Editor::Skill => &[5, 6, 7, 8][..],
            Editor::Ability => &[5][..],
            Editor::Tactics => &[3, 6, 8, 9, 10][..],
            _ => &[],
        } {
            row[index] = "0".into();
        }
        if editor == Editor::OfflineItem
            && let Some(name) = metadata["fixed_names"][id.to_string()].as_str()
        {
            row[1] = name.into();
        }
    }
    Ok(row)
}
fn show_statistics(ui: &mut egui::Ui, stats: &Result<Value, String>) {
    match stats {
        Ok(stats) => {
            ui.label(format!(
                "対象 {} / 除外 {}",
                stats["included"], stats["excluded"]
            ));
            if let Some(groups) = stats["groups"].as_array() {
                for group in groups {
                    ui.label(format!("BP {} / {}件", group["bp"], group["count"]));
                    if let Some(fields) = group["fields"].as_array() {
                        for (name, value) in ["HP", "攻撃", "防御", "速度"].into_iter().zip(fields)
                        {
                            ui.label(format!(
                                "{name}: 平均 {} / 中央 {} / 最大 {} / 最小 {}",
                                value["mean"], value["median"], value["max"], value["min"]
                            ));
                        }
                    }
                }
            }
        }
        Err(error) => {
            ui.label(error);
        }
    }
}
