use crate::list_ui;
use eframe::egui;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct SceneBrowser {
    folder: String,
    filter: String,
    search_all: bool,
    list: list_ui::ListState,
}

impl SceneBrowser {
    pub(crate) fn reveal(&mut self, name: &str) {
        self.folder = parent(name).to_owned();
        self.search_all = false;
        self.filter.clear();
    }

    pub(crate) fn show<'a>(
        &mut self,
        ui: &mut egui::Ui,
        names: impl IntoIterator<Item = &'a str>,
        selected: &str,
    ) -> Option<String> {
        let names: Vec<_> = names.into_iter().collect();
        if !self.folder.is_empty()
            && !names.iter().any(|name| {
                name.strip_prefix(&self.folder)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
        {
            self.folder.clear();
        }
        self.folders(ui, &names);
        let search = list_ui::search(
            ui,
            "scene-search",
            &mut self.filter,
            "シーン名を検索",
            false,
            true,
        );
        ui.checkbox(&mut self.search_all, "全フォルダーから検索");
        let query = list_ui::SearchQuery::new(&self.filter);
        let items: Vec<_> = names
            .into_iter()
            .filter(|name| (self.search_all || parent(name) == self.folder) && query.matches(name))
            .map(|name| list_ui::Item {
                key: name,
                label: if self.search_all {
                    name
                } else {
                    name.rsplit('/').next().unwrap_or(name)
                },
                tooltip: name,
            })
            .collect();
        ui.label(format!("{}件", items.len()));
        ui.push_id((&self.folder, self.search_all), |ui| {
            self.list.show(
                ui,
                &items,
                Some(selected),
                &search,
                list_ui::Options {
                    id: "scene-results",
                    row_height: 26.0,
                    max_height: Some(240.0),
                    select_on_move: false,
                    reveal: false,
                },
            )
        })
        .inner
    }

    fn folders(&mut self, ui: &mut egui::Ui, names: &[&str]) {
        if let Some(folder) = list_ui::folder_path(ui, &format!("scene/{}", self.folder), "scene") {
            self.folder = folder
                .strip_prefix("scene")
                .unwrap_or_default()
                .trim_start_matches('/')
                .into();
            self.search_all = false;
        }
        let children: BTreeSet<_> = names
            .iter()
            .filter_map(|name| {
                let relative = if self.folder.is_empty() {
                    *name
                } else {
                    name.strip_prefix(&self.folder)?.strip_prefix('/')?
                };
                relative.split_once('/').map(|(child, _)| child)
            })
            .collect();
        let mut destination = None;
        egui::ScrollArea::vertical()
            .id_salt(("scene-folders", &self.folder))
            .max_height(132.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if !self.folder.is_empty()
                    && list_ui::navigation_row(ui, "↑ 上へ", false, parent(&self.folder)).clicked()
                {
                    destination = Some(parent(&self.folder).to_owned());
                }
                for child in children {
                    if list_ui::navigation_row(ui, &format!("📁 {child}"), false, child).clicked()
                    {
                        destination = Some(if self.folder.is_empty() {
                            child.to_owned()
                        } else {
                            format!("{}/{child}", self.folder)
                        });
                    }
                }
            });
        if let Some(folder) = destination {
            self.folder = folder;
            self.search_all = false;
        }
    }
}

fn parent(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(parent, _)| parent)
}
