use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tools_platform::invoke;

#[derive(Default)]
pub struct QuestCatalog {
    root: PathBuf,
    index: Value,
    order: Vec<String>,
    selected: usize,
    title: String,
    labels: BTreeMap<String, String>,
    pub(crate) label_revision: u64,
    search: String,
    list: crate::list_ui::ListState,
}
impl QuestCatalog {
    pub fn label(&self, file: &str) -> Option<&str> {
        self.labels.get(file).map(String::as_str)
    }
    pub fn reload(&mut self, root: &Path) -> Result<(), String> {
        let previous = self.order.get(self.selected).cloned();
        let (index, _) = invoke(
            &json!({"operation":"quest_index","root":root}),
            std::io::empty(),
        )
        .map_err(|e| e.to_string())?;
        if self.root != root {
            self.search.clear();
            self.list = Default::default();
        }
        self.root = root.into();
        self.index = index;
        self.order = self.index["items"]
            .as_array()
            .ok_or("クエスト一覧の形式が不正です。")?
            .iter()
            .filter_map(|row| row["path"].as_str().map(str::to_owned))
            .collect();
        self.labels = self.index["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                Some((
                    row["path"].as_str()?.to_owned(),
                    format!(
                        "{} {}",
                        row["id"],
                        row["title"].as_str().unwrap_or_default()
                    ),
                ))
            })
            .collect();
        self.label_revision = self.label_revision.wrapping_add(1);
        self.selected = previous
            .and_then(|file| self.order.iter().position(|item| item == &file))
            .unwrap_or_default();
        self.title = self.index["items"][self.selected]["title"]
            .as_str()
            .unwrap_or_default()
            .into();
        Ok(())
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
        editable: bool,
    ) -> bool {
        let mut refresh = false;
        egui::CollapsingHeader::new("クエスト一覧管理")
            .default_open(true)
            .show(ui, |ui| {
                if (self.root != root || self.index.is_null() || ui.button("一覧を更新").clicked())
                    && let Err(error) = self.reload(root) {
                    *status = error;
                    return;
                }
                if self.order.is_empty() {
                    ui.label("クエストがありません");
                    return;
                }
                if !self.select_quest(ui) {
                    return;
                }
                let unfiltered = self.search.trim().is_empty();
                ui.horizontal(|ui| {
                    if ui.add_enabled(editable && unfiltered && self.selected > 0, egui::Button::new("上へ移動")).clicked() {
                        self.order.swap(self.selected, self.selected - 1);
                        self.selected -= 1;
                    }
                    if ui.add_enabled(editable && unfiltered && self.selected + 1 < self.order.len(), egui::Button::new("下へ移動")).clicked() {
                        self.order.swap(self.selected, self.selected + 1);
                        self.selected += 1;
                    }
                });
                if !unfiltered {
                    ui.label("並び替えは検索を解除してから行えます。");
                }
                if self.index["reorder_locked"] == true {
                    ui.weak("現在のクエスト一覧は再採番できません。");
                }
                if !editable {
                    ui.weak("開いているクエストの編集内容を保存すると、タイトルや並び順を確定できます。");
                }
                let file = &self.order[self.selected];
                crate::list_ui::path_label(ui, self.label(file).unwrap_or(file));
                ui.horizontal(|ui| {
                    ui.label("タイトル");
                    ui.add(egui::TextEdit::singleline(&mut self.title).desired_width((ui.available_width() - 100.0).max(1.0)));
                    if ui.add_enabled(editable, egui::Button::new("保存")).clicked() {
                        *status = self.save_title(root).map(|_| "クエスト名を保存しました。".into()).unwrap_or_else(|error| error);
                    }
                });
                if ui.add_enabled(editable && unfiltered && self.index["reorder_locked"] != true, egui::Button::new("並び順を確定")).clicked()
                    && rfd::MessageDialog::new().set_title("クエストの並び替え").set_description("表示順にクエストファイルの番号を振り直しますか？ バックアップは保持されます。").set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes {
                    match self.save_order(root) {
                        Ok(()) => { refresh = true; *status = "並び順を保存しました。".into(); }
                        Err(error) => *status = error,
                    }
                }
            });
        refresh
    }

    fn select_quest(&mut self, ui: &mut egui::Ui) -> bool {
        let search = crate::list_ui::search(
            ui,
            "quest-catalog-search",
            &mut self.search,
            "ID・タイトルを検索",
            false,
            true,
        );
        let query = crate::list_ui::SearchQuery::new(&self.search);
        let items: Vec<_> = self
            .order
            .iter()
            .filter_map(|file| {
                let label = self.labels.get(file).map(String::as_str).unwrap_or(file);
                (query.matches(label) || query.matches(file)).then_some(crate::list_ui::Item {
                    key: file,
                    label,
                    tooltip: file,
                })
            })
            .collect();
        ui.label(format!("表示 {} / {}件", items.len(), self.order.len()));
        let selected = self.order.get(self.selected).map(String::as_str);
        let fallback = items
            .first()
            .filter(|_| !items.iter().any(|item| Some(item.key) == selected))
            .map(|item| item.key.to_owned());
        if let Some(file) = self
            .list
            .show(
                ui,
                &items,
                selected,
                &search,
                crate::list_ui::Options {
                    id: "quest-catalog-rows",
                    row_height: 26.0,
                    max_height: Some(180.0),
                    select_on_move: true,
                    reveal: false,
                },
            )
            .or(fallback)
            && let Some(index) = self.order.iter().position(|path| path == &file)
            && index != self.selected
        {
            self.selected = index;
            self.title = self.index["items"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|row| row["path"] == file)
                .and_then(|row| row["title"].as_str())
                .unwrap_or_default()
                .into();
        }
        !items.is_empty()
    }

    fn save_title(&mut self, root: &Path) -> Result<(), String> {
        let id = self.index["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["path"] == self.order[self.selected])
            .map(|row| row["id"].clone())
            .ok_or("クエストが見つかりません。")?;
        invoke(&json!({"operation":"quest_title","root":root,"id":id,"title":self.title,"revision":self.index["revision"]}), std::io::empty()).map_err(|error| error.to_string())?;
        let pending_order = self.order.clone();
        let selected = self.selected;
        self.reload(root)?;
        // A title edit must not silently discard a pending order of the same files.
        let before: std::collections::BTreeSet<_> = pending_order.iter().collect();
        let after: std::collections::BTreeSet<_> = self.order.iter().collect();
        if before == after {
            self.order = pending_order;
            self.selected = selected;
        }
        Ok(())
    }

    fn save_order(&mut self, root: &Path) -> Result<(), String> {
        let stamp = tools_desktop::backup_stamp()?;
        let request = json!({"revision":self.index["revision"],"ordered_paths":self.order,"backup_id":format!("native_{stamp}_{}",std::process::id())});
        let encoded = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
        invoke(
            &json!({"operation":"quest_reorder","root":root}),
            encoded.as_slice(),
        )
        .map_err(|error| error.to_string())?;
        self.reload(root)
    }
}
