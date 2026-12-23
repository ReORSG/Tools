use crate::scene_view::{AssetRef, Document, SceneDocument, commands::clipboard::Clipboard, egui};

#[derive(Default)]
pub(in crate::scene_view) struct ImportScene {
    open: bool,
    files: std::collections::BTreeMap<String, String>,
    browser: crate::widgets::scene_browser::SceneBrowser,
    file: String,
    source: Option<SceneDocument>,
    selected: std::collections::BTreeSet<AssetRef>,
    asset_filter: String,
}

impl ImportScene {
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.open
    }
    pub(in crate::scene_view) fn open(&mut self, document: &Document) -> Result<(), String> {
        self.files =
            tools_desktop::scene_catalog::catalogue(document.root(), Some(&document.file))?;
        self.file.clear();
        self.source = None;
        self.selected.clear();
        self.asset_filter.clear();
        self.open = true;
        Ok(())
    }

    pub(in crate::scene_view) fn show(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        scene: &SceneDocument,
        status: &mut String,
    ) -> Option<(SceneDocument, std::collections::BTreeSet<AssetRef>)> {
        if !self.open {
            return None;
        }
        let mut open = true;
        let mut result = None;
        egui::Window::new("別シーンからアセットをコピー")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                let previous = self.file.clone();
                egui::ComboBox::from_id_salt("copy-source-scene")
                    .width(ui.available_width().max(1.0))
                    .truncate()
                    .height(480.0)
                    .close_behavior(egui::popup::PopupCloseBehavior::CloseOnClickOutside)
                    .selected_text(if self.file.is_empty() {
                        "シーンを選択"
                    } else {
                        &self.file
                    })
                    .show_ui(ui, |ui| {
                        if let Some(name) = self.browser.show(
                            ui,
                            self.files.keys().map(String::as_str),
                            tools_desktop::scene_catalog::name(&self.file).unwrap_or_default(),
                        ) && let Some(file) = self.files.get(&name)
                        {
                            self.file = file.clone();
                            ui.memory_mut(|memory| memory.close_popup());
                        }
                    });
                if previous != self.file {
                    self.selected.clear();
                    self.asset_filter.clear();
                    self.source = None;
                    match Document::open(document.root(), tools_desktop::Editor::Scene, &self.file)
                        .and_then(|source| {
                            tools_desktop::parse_resolved_scene(source.text.as_bytes(), None)
                        }) {
                        Ok(source) => self.source = Some(source),
                        Err(error) => *status = error,
                    }
                }
                if let Some(source) = &self.source {
                    match source.layout() {
                        Ok(layout) => {
                            crate::list_ui::search(
                                ui,
                                "copy-asset-search",
                                &mut self.asset_filter,
                                "アセット名を検索",
                                false,
                                false,
                            );
                            let query = crate::list_ui::SearchQuery::new(&self.asset_filter);
                            let assets: Vec<_> = layout
                                .layers
                                .iter()
                                .filter(|reference| {
                                    layout.nodes[*reference].owner.is_none()
                                        && query.matches(reference.as_str())
                                })
                                .collect();
                            ui.label(format!(
                                "{}件 / {}件選択",
                                assets.len(),
                                self.selected.len()
                            ));
                            egui::ScrollArea::vertical().max_height(400.0).show_rows(
                                ui,
                                ui.spacing().interact_size.y,
                                assets.len(),
                                |ui, range| {
                                    for &reference in &assets[range] {
                                        let mut checked = self.selected.contains(reference);
                                        if ui.checkbox(&mut checked, reference.as_str()).changed() {
                                            if checked {
                                                self.selected.insert(reference.clone());
                                            } else {
                                                self.selected.remove(reference);
                                            }
                                        }
                                    }
                                },
                            );
                            if ui
                                .add_enabled(
                                    !self.selected.is_empty(),
                                    egui::Button::new("選択したアセットをコピー"),
                                )
                                .clicked()
                            {
                                match Clipboard::capture(source, &self.selected)
                                    .and_then(|mut clipboard| clipboard.paste(scene))
                                {
                                    Ok(next) => result = Some(next),
                                    Err(error) => *status = error,
                                }
                            }
                        }
                        Err(error) => {
                            ui.colored_label(egui::Color32::YELLOW, format!("{error:?}"));
                        }
                    }
                }
            });
        self.open = open && result.is_none();
        result
    }
}
