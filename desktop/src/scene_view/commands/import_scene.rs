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
    candidates: Vec<AssetRef>,
    selected_only: bool,
    load_error: String,
}

impl ImportScene {
    fn reset_source(&mut self) {
        self.source = None;
        self.selected.clear();
        self.asset_filter.clear();
        self.selected_only = false;
        self.candidates.clear();
        self.load_error.clear();
    }

    fn load(&mut self, document: &Document) -> Result<(), String> {
        self.reset_source();
        let document = Document::open(document.root(), tools_desktop::Editor::Scene, &self.file)?;
        let source = tools_desktop::parse_resolved_scene(document.text.as_bytes(), None)?;
        let layout = source.layout().map_err(|error| format!("{error:?}"))?;
        self.candidates = layout
            .layers
            .iter()
            .filter(|reference| layout.nodes[*reference].owner.is_none())
            .cloned()
            .collect();
        self.source = Some(source);
        Ok(())
    }

    fn choices(&mut self, ui: &mut egui::Ui, reset: bool) -> bool {
        let search = crate::list_ui::search(
            ui,
            "copy-asset-search",
            &mut self.asset_filter,
            "種類・アセット名で検索",
            false,
            false,
        );
        let review = ui
            .checkbox(&mut self.selected_only, "選択中だけ表示")
            .changed();
        let query = crate::list_ui::SearchQuery::new(&self.asset_filter);
        let assets: Vec<_> = self
            .candidates
            .iter()
            .filter(|reference| {
                (!self.selected_only || self.selected.contains(*reference))
                    && super::layers::matches_layer(&query, reference)
            })
            .collect();
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "表示 {} / {}件",
                assets.len(),
                self.candidates.len()
            ));
            if ui
                .add_enabled(!assets.is_empty(), egui::Button::new("表示中を選択"))
                .clicked()
            {
                self.selected
                    .extend(assets.iter().map(|reference| (*reference).clone()));
            }
            if ui
                .add_enabled(!self.selected.is_empty(), egui::Button::new("全選択解除"))
                .clicked()
            {
                self.selected.clear();
                self.selected_only = false;
            }
            copy = ui
                .add_enabled(
                    !self.selected.is_empty(),
                    egui::Button::new(format!("選択した{}件をコピー", self.selected.len())),
                )
                .clicked();
        });
        let hidden = self.selected.len()
            - assets
                .iter()
                .filter(|reference| self.selected.contains(**reference))
                .count();
        if hidden > 0 {
            ui.weak(format!("検索で非表示の選択 {hidden}件もコピーします。"));
        }
        if assets.is_empty() {
            ui.weak("表示できるアセットがありません。");
        }
        let mut list = egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 270.0).clamp(64.0, 400.0));
        if reset || search.changed || review {
            list = list.vertical_scroll_offset(0.0);
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        list.show_rows(
            ui,
            ui.spacing().interact_size.y,
            assets.len(),
            |ui, range| {
                for &reference in &assets[range] {
                    let mut checked = self.selected.contains(reference);
                    let (kind, name) = reference.parts();
                    let label = format!("{}  {name}", crate::scene_view::kind_label(kind));
                    if ui
                        .add(egui::Checkbox::new(
                            &mut checked,
                            egui::RichText::new(label),
                        ))
                        .on_hover_text(reference.as_str())
                        .changed()
                    {
                        if checked {
                            self.selected.insert(reference.clone());
                        } else {
                            self.selected.remove(reference);
                        }
                    }
                }
            },
        );
        copy
    }

    pub(in crate::scene_view) fn active(&self) -> bool {
        self.open
    }
    pub(in crate::scene_view) fn open(&mut self, document: &Document) -> Result<(), String> {
        self.files =
            tools_desktop::scene_catalog::catalogue(document.root(), Some(&document.file))?;
        self.file.clear();
        self.reset_source();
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
                let changed = previous != self.file;
                if (changed || (!self.load_error.is_empty() && ui.button("再読込").clicked()))
                    && let Err(error) = self.load(document)
                {
                    self.load_error = error;
                }
                if !self.load_error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.load_error);
                }
                if self.source.is_some()
                    && self.choices(ui, changed)
                    && let Some(source) = &self.source
                {
                    match Clipboard::capture(source, &self.selected)
                        .and_then(|mut clipboard| clipboard.paste(scene))
                    {
                        Ok(next) => result = Some(next),
                        Err(error) => *status = error,
                    }
                }
            });
        self.open = open && result.is_none();
        result
    }
}
