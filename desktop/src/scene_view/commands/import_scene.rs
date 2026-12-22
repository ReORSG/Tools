use crate::scene_view::{AssetRef, Document, SceneDocument, commands::clipboard::Clipboard, egui};

#[derive(Default)]
pub(in crate::scene_view) struct ImportScene {
    open: bool,
    files: Vec<String>,
    file: String,
    source: Option<SceneDocument>,
    selected: std::collections::BTreeSet<AssetRef>,
}

impl ImportScene {
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.open
    }
    pub(in crate::scene_view) fn open(&mut self, document: &Document) -> Result<(), String> {
        self.files = tools_desktop::Editor::Scene
            .files(document.root())?
            .into_iter()
            .filter(|file| file != &document.file)
            .collect();
        self.file.clear();
        self.source = None;
        self.selected.clear();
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
                    .selected_text(if self.file.is_empty() {
                        "シーンを選択"
                    } else {
                        &self.file
                    })
                    .show_ui(ui, |ui| {
                        for file in &self.files {
                            if crate::list_ui::navigation_row(ui, file, self.file == *file, file)
                                .clicked()
                            {
                                self.file = file.clone();
                                ui.close_menu();
                            }
                        }
                    });
                if previous != self.file {
                    self.selected.clear();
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
                            egui::ScrollArea::vertical()
                                .max_height(400.0)
                                .show(ui, |ui| {
                                    for reference in layout.layers.iter().filter(|reference| {
                                        layout.nodes[*reference].owner.is_none()
                                    }) {
                                        let mut checked = self.selected.contains(reference);
                                        if ui.checkbox(&mut checked, reference.as_str()).changed() {
                                            if checked {
                                                self.selected.insert(reference.clone());
                                            } else {
                                                self.selected.remove(reference);
                                            }
                                        }
                                    }
                                });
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
