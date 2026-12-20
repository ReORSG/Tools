use crate::scene_view::{AssetRef, BTreeMap, commands::shortcuts, egui, kind_label};
use scene_logic::document::PreparedDocument;
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::scene_view) struct Layers {
    pub(in crate::scene_view) layer_focus: Option<egui::Id>,
    layer_anchor: Option<AssetRef>,
    pub(in crate::scene_view) rename_open: bool,
    pub(in crate::scene_view) selected: Option<AssetRef>,
    pub(in crate::scene_view) selected_roots: BTreeSet<AssetRef>,
    pub(in crate::scene_view) drag_origins: BTreeMap<AssetRef, [f64; 2]>,
    pub(in crate::scene_view) rename: String,
    pub(in crate::scene_view) layer_search: String,
    pub(in crate::scene_view) focus_layer_search: bool,
    pub(in crate::scene_view) editor_visibility: BTreeMap<String, bool>,
    pub(in crate::scene_view) layer_drag: Option<AssetRef>,
}
pub(in crate::scene_view) struct Interaction<'a> {
    pub layer_target: Option<AssetRef>,
    pub layer_menu: Option<egui::Response>,
    pub references: Vec<&'a AssetRef>,
}
impl Layers {
    pub(in crate::scene_view) fn clear_focus(&mut self) {
        self.layer_focus = None;
        self.layer_anchor = None;
    }

    pub(in crate::scene_view) fn show<'a>(
        &mut self,
        ui: &mut egui::Ui,
        prepared: &'a PreparedDocument<'_>,
        visible: &BTreeSet<String>,
    ) -> Interaction<'a> {
        self.selected_roots
            .retain(|reference| prepared.layout.nodes.contains_key(reference));
        ui.horizontal(|ui| {
            ui.strong("レイヤー");
            ui.label(format!("{}件選択", self.selected_roots.len()));
        });
        crate::list_ui::search(
            ui,
            "scene-layer-search",
            &mut self.layer_search,
            "レイヤー名を検索",
            std::mem::take(&mut self.focus_layer_search),
            false,
        );
        let search = crate::list_ui::SearchQuery::new(&self.layer_search);
        let layers = prepared.layout.layers.iter().collect::<BTreeSet<_>>();
        let references = prepared
            .layout
            .layers
            .iter()
            .rev()
            .chain(
                prepared
                    .layout
                    .nodes
                    .keys()
                    .filter(|reference| !layers.contains(reference)),
            )
            .filter(|reference| search.matches(reference.as_str()))
            .collect::<Vec<_>>();
        let mut layer_menu = None;
        let mut layer_target = None;
        egui::ScrollArea::vertical()
            .id_salt("scene-layers")
            .max_height((ui.available_height() - 66.0).max(32.0))
            .show_rows(ui, 26.0, references.len(), |ui, range| {
                for &reference in &references[range] {
                    let root = layers.contains(reference)
                        && prepared.layout.nodes[reference].owner.is_none();
                    let layer = self.row(
                        ui,
                        reference,
                        visible.contains(reference.as_str()),
                        root,
                        search.is_empty(),
                    );
                    if layer.has_focus() {
                        shortcuts::lock_arrow_focus(ui.ctx(), layer.id);
                    }
                    if root
                        && search.is_empty()
                        && layer.drag_started_by(egui::PointerButton::Primary)
                    {
                        self.layer_drag = Some(reference.clone());
                    }
                    if root
                        && self.layer_drag.is_some()
                        && ui
                            .input(|input| input.pointer.interact_pos())
                            .is_some_and(|point| layer.rect.contains(point))
                    {
                        layer_target = Some(reference.clone());
                        ui.painter().rect_stroke(
                            layer.rect,
                            0.0,
                            egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if layer.secondary_clicked() || layer.context_menu_opened() {
                        layer_menu = Some(layer.clone());
                    }
                    if layer.clicked() || layer.secondary_clicked() {
                        self.select(ui, &layer, reference, root, &references, prepared);
                    }
                }
            });

        Interaction {
            layer_target,
            layer_menu,
            references,
        }
    }
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        reference: &AssetRef,
        shown: bool,
        root: bool,
        unfiltered: bool,
    ) -> egui::Response {
        let (kind, name) = reference.parts();
        let selected =
            self.selected.as_ref() == Some(reference) || self.selected_roots.contains(reference);
        ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [36.0, 26.0],
                    egui::Button::new(if shown { "表示" } else { "非表示" }),
                )
                .clicked()
            {
                self.editor_visibility
                    .insert(reference.as_str().to_owned(), !shown);
            }
            ui.add_sized(
                [ui.available_width(), 26.0],
                egui::Button::new(format!(
                    "{}{}  {name}",
                    if root { "" } else { "  " },
                    kind_label(kind)
                ))
                .selected(selected)
                .sense(if root && unfiltered {
                    egui::Sense::click_and_drag()
                } else {
                    egui::Sense::click()
                })
                .wrap_mode(egui::TextWrapMode::Truncate),
            )
            .on_hover_text(reference.as_str())
        })
        .inner
    }
    fn select(
        &mut self,
        ui: &egui::Ui,
        layer: &egui::Response,
        reference: &AssetRef,
        root: bool,
        references: &[&AssetRef],
        prepared: &PreparedDocument<'_>,
    ) {
        layer.request_focus();
        shortcuts::lock_arrow_focus(ui.ctx(), layer.id);
        self.layer_focus = Some(layer.id);
        if layer.secondary_clicked() && self.selected_roots.contains(reference) {
            self.selected = Some(reference.clone());
        } else if root
            && layer.clicked()
            && ui.input(|input| input.modifiers.shift)
            && let Some(anchor) = self
                .layer_anchor
                .as_ref()
                .and_then(|anchor| references.iter().position(|reference| *reference == anchor))
            && let Some(index) = references.iter().position(|entry| *entry == reference)
        {
            if !ui.input(|input| input.modifiers.command) {
                self.selected_roots.clear();
            }
            self.selected_roots.extend(
                references[anchor.min(index)..=anchor.max(index)]
                    .iter()
                    .filter(|reference| {
                        prepared.layout.nodes[**reference].owner.is_none()
                            && prepared.layout.layers.contains(reference)
                    })
                    .map(|reference| (*reference).clone()),
            );
            self.selected = Some(reference.clone());
        } else if root && layer.clicked() && ui.input(|input| input.modifiers.command) {
            if !self.selected_roots.remove(reference) {
                self.selected_roots.insert(reference.clone());
            }
            self.selected = self.selected_roots.last().cloned();
            self.layer_anchor = Some(reference.clone());
        } else {
            self.selected_roots.clear();
            if root {
                self.selected_roots.insert(reference.clone());
            }
            self.selected = Some(reference.clone());
            self.layer_anchor = Some(reference.clone());
        }
        if root && layer.double_clicked() && self.selected_roots.len() == 1 {
            self.rename = reference.parts().1.to_owned();
            self.rename_open = true;
        }
        self.drag_origins.clear();
    }
}
