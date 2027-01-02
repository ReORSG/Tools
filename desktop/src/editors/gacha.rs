mod assigned;
mod picker;

use crate::json_form::set_text;
use eframe::egui;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use tools_core::gacha::{self, RARITIES};
use tools_desktop::{Document, Editor, master, other_documents};

#[derive(Default)]
pub struct GachaEditor {
    rarity: usize,
    master_files: Vec<String>,
    document: Option<(PathBuf, String)>,
    collections: Value,
    labels: BTreeMap<u32, String>,
    assigned: assigned::Assigned,
    picker: Option<picker::Picker>,
    focus_search: bool,
    parsed: Option<(String, Value)>,
    loaded: BTreeSet<&'static str>,
    hits: Option<(String, [usize; 4])>,
    schedule_days: crate::quests::quest_view::items::FieldDraft,
}

impl GachaEditor {
    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

    pub fn modal_open(&self) -> bool {
        self.picker.is_some()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        if !matches!(&self.document, Some((root, file)) if root == doc.root() && file == &doc.file)
        {
            *self = Self {
                document: Some((doc.root().to_owned(), doc.file.clone())),
                collections: master::character_collections(doc.root()),
                ..Self::default()
            };
            self.refresh_masters(doc, status, false);
        }
        self.master_selector(ui, doc, status);
        let (text, mut table) = match self.parsed.take() {
            Some(cached) if cached.0 == doc.text => cached,
            _ => {
                self.invalidate_rows();
                match tools_core::json::parse(doc.text.as_bytes(), gacha::MAX_TABLE_BYTES) {
                    Ok(table) => (doc.text.clone(), table),
                    Err(error) => {
                        ui.label(format!("排出候補を読み込めません。{error}"));
                        return;
                    }
                }
            }
        };
        if gacha::table_id(&doc.file).is_some_and(|id| id != 0) {
            let mut date = table["start_date"].as_str().unwrap_or("").to_owned();
            let mut days = table["duration_days"].clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("開始日（JST・MM-DD）");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut date).desired_width(60.0))
                    .changed();
                ui.label("開催日数");
                changed |= self.schedule_days.show_step(
                    ui,
                    &mut days,
                    crate::quests::quest_view::items::text,
                    |raw| {
                        raw.trim()
                            .parse::<u64>()
                            .ok()
                            .filter(|&n| n > 0)
                            .map(Value::from)
                            .ok_or_else(|| "開催日数は1以上の整数です。".into())
                    },
                    crate::widgets::numeric_input::Step::Unit,
                );
            });
            if changed {
                table["start_date"] = Value::from(date);
                table["duration_days"] = days;
                set_text(doc, &table, status);
            }
        }
        let searching = !self.assigned.search.trim().is_empty();
        if searching
            && self
                .hits
                .as_ref()
                .is_none_or(|(q, _)| q != &self.assigned.search)
        {
            for rarity in RARITIES {
                self.load_pool(doc.root(), &table, rarity);
            }
            let query = crate::list_ui::SearchQuery::new(&self.assigned.search);
            let hits = RARITIES.map(|rarity| {
                table[rarity]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(character_id)
                    .filter(|id| self.labels.get(id).is_some_and(|name| query.matches(name)))
                    .count()
            });
            self.hits = Some((self.assigned.search.clone(), hits));
        } else if !searching {
            self.hits = None;
        }
        self.rarity_tabs(ui, &table, basename(&doc.file).starts_with("gacha_rare_"));
        let rarity = RARITIES[self.rarity];
        if doc.reference.is_none() {
            ui.label("候補を追加するにはキャラクターマスターを選択してください。");
        }
        if ui
            .add_enabled(
                doc.reference.is_some(),
                egui::Button::new(format!("{rarity} に候補を追加…")),
            )
            .clicked()
        {
            self.open_picker(doc, &table, status);
        }
        self.load_pool(doc.root(), &table, rarity);
        let Some(rows) = table[rarity].as_array_mut() else {
            ui.label(format!("{rarity} の候補一覧が不正です。"));
            return;
        };
        let changed = self.assigned.show(
            ui,
            rarity,
            rows,
            &self.labels,
            self.picker.is_none() && std::mem::take(&mut self.focus_search),
        );
        match self.assigned.apply_transfer(&mut table, rarity) {
            Ok(Some(message)) => {
                set_text(doc, &table, status);
                *status = message;
            }
            Ok(None) if changed => set_text(doc, &table, status),
            Ok(None) => {}
            Err(error) => *status = error,
        }
        if let Some(picker) = &mut self.picker
            && picker.show(ui, &self.labels, |target, candidates| {
                let rarity = RARITIES[target];
                let ids = current_master_ids(doc)?;
                let updated = gacha::editor_add(&table, rarity, &candidates, &ids)?;
                set_text(doc, &updated, status);
                self.rarity = target;
                self.assigned = assigned::Assigned::default();
                *status = format!("{rarity} に{}件追加しました。", candidates.len());
                Ok(())
            })
        {
            self.picker = None;
        }
        if text == doc.text {
            self.parsed = Some((text, table));
        }
    }

    fn invalidate_rows(&mut self) {
        self.loaded.clear();
        self.hits = None;
        self.assigned.invalidate();
    }

    fn load_pool(&mut self, root: &Path, table: &Value, rarity: &'static str) {
        if self.loaded.insert(rarity) {
            let ids: Vec<_> = table[rarity]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(character_id)
                .collect();
            self.load_labels(root, &ids);
        }
    }

    fn rarity_tabs(&mut self, ui: &mut egui::Ui, table: &Value, rare: bool) {
        let previous = self.rarity;
        let summary = gacha::editor_summary(table).ok();
        ui.weak("レアリティごとの排出率は固定です。各枠の候補は均等に抽選されます。");
        // Card width = (available width − gaps between columns) / column count.
        let columns = if ui.available_width() >= 600.0 { 4 } else { 2 };
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        for chunk in RARITIES.chunks(columns) {
            ui.horizontal(|ui| {
                for &rarity in chunk {
                    let count = table[rarity].as_array().map_or(0, Vec::len);
                    let heading = if count == 0 {
                        format!("{rarity}  未設定")
                    } else {
                        format!("{rarity}  {count}件")
                    };
                    let mut text = heading;
                    if let Some((_, hits)) = &self.hits
                        && let Some(index) = RARITIES.iter().position(|key| *key == rarity)
                    {
                        text.push_str(&format!("\n検索一致 {}件", hits[index]));
                    }
                    if let Some(summary) = &summary {
                        let row = &summary["rarities"][rarity];
                        for (label, weights, key) in [
                            ("通常", "normal_weights", "normal_percent_per_character"),
                            (
                                "10枠目",
                                "rare_tenth_weights",
                                "rare_tenth_percent_per_character",
                            ),
                        ]
                        .into_iter()
                        .take(if rare { 2 } else { 1 })
                        {
                            let weight = &summary[weights][rarity];
                            text.push_str(&format!("\n{label} {weight}%"));
                            if let Some(percent) = row[key].as_f64() {
                                text.push_str(&format!("\n1体 {percent:.6}%"));
                            }
                        }
                    }
                    let button = egui::Button::new(text).selected(RARITIES[self.rarity] == rarity);
                    if ui
                        .add(button.min_size(egui::vec2(width.max(1.0), 0.0)))
                        .clicked()
                        && let Some(index) = RARITIES.iter().position(|key| *key == rarity)
                    {
                        self.rarity = index;
                    }
                }
            });
        }
        if self.rarity != previous {
            self.assigned.reset_selection();
        }
        let empty = RARITIES
            .into_iter()
            .filter(|key| table[*key].as_array().is_some_and(Vec::is_empty))
            .collect::<Vec<_>>();
        if !empty.is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "保存するには {} に各1件以上追加してください。",
                    empty.join("・")
                ),
            );
        }
    }

    fn master_selector(&mut self, ui: &mut egui::Ui, doc: &mut Document, status: &mut String) {
        let selected = doc.reference.as_ref().map(|reference| reference.0.as_str());
        let mut change = None;
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("キャラクターマスター");
            egui::ComboBox::from_id_salt("gacha-master")
                .selected_text(selected.map_or("選択", basename))
                .show_ui(ui, |ui| {
                    for file in &self.master_files {
                        if ui
                            .selectable_label(selected == Some(file), basename(file))
                            .on_hover_text(file)
                            .clicked()
                        {
                            change = Some(file.clone());
                        }
                    }
                })
                .response
                .on_hover_text(selected.unwrap_or_default());
            refresh = ui.small_button("再読込").clicked();
        });
        if refresh {
            self.refresh_masters(doc, status, true);
        } else if let Some(file) = change {
            match doc.set_master(&file) {
                Ok(()) => {
                    self.picker = None;
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
    }

    fn refresh_masters(&mut self, doc: &mut Document, status: &mut String, refresh: bool) {
        self.master_files = match Editor::Character.files(doc.root()) {
            Ok(files) => files,
            Err(error) => {
                *status = error;
                return;
            }
        };
        if refresh {
            self.picker = None;
            self.collections = master::character_collections(doc.root());
            self.labels.clear();
            self.invalidate_rows();
        }
        let preferred = tools_core::tool_catalog::default_master_path("character").ok();
        let selected = doc.reference.as_ref().map(|reference| &reference.0);
        let target = selected
            .filter(|path| self.master_files.contains(path))
            .or_else(|| {
                preferred
                    .as_ref()
                    .filter(|path| self.master_files.contains(path))
            })
            .or_else(|| (self.master_files.len() == 1).then(|| &self.master_files[0]));
        if refresh || selected.is_none() {
            if let Some(target) = target.cloned() {
                match doc.set_master(&target) {
                    Ok(()) => status.clear(),
                    Err(error) => *status = error,
                }
            } else {
                doc.reference = None;
            }
        }
    }

    fn open_picker(&mut self, doc: &Document, table: &Value, status: &mut String) {
        match current_master_ids(doc) {
            Ok(ids) => {
                let assigned: BTreeSet<_> = RARITIES
                    .iter()
                    .flat_map(|key| table[key].as_array().into_iter().flatten())
                    .filter_map(character_id)
                    .collect();
                let available: Vec<_> = ids.difference(&assigned).copied().collect();
                self.load_labels(doc.root(), &available);
                self.picker = Some(picker::Picker::new(available, self.rarity));
            }
            Err(error) => *status = error,
        }
    }

    fn load_labels(&mut self, root: &Path, ids: &[u32]) {
        let missing: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| !self.labels.contains_key(id))
            .collect();
        if missing.is_empty() {
            return;
        }
        master::load_character_records(root, &missing, &mut self.collections);
        let names = tools_core::character::display_names(&missing, &self.collections);
        for id in missing {
            let label = names[id.to_string()]
                .as_str()
                .map_or_else(|| id.to_string(), |name| format!("{id}  {name}"));
            self.labels.insert(id, label);
        }
    }
}

fn current_master_ids(doc: &Document) -> Result<BTreeSet<u32>, String> {
    let reference = doc
        .reference
        .as_ref()
        .ok_or("キャラクターマスターを選択してください。")?;
    other_documents::master_ids(doc.root(), reference)
}

fn character_id(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?).ok()
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
