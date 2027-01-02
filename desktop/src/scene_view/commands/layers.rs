use crate::scene_view::{
    AssetRef, BTreeMap, SceneDocument, Value,
    commands::{groups, shortcuts},
    egui, kind_label,
};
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
    pub(in crate::scene_view) locked: BTreeSet<AssetRef>,
    pub(in crate::scene_view) layer_drag: Option<AssetRef>,
    reveal_layer: Option<AssetRef>,
    visible_range: std::ops::Range<usize>,
}
pub(in crate::scene_view) struct Interaction<'a> {
    pub layer_edit: Option<Result<Value, String>>,
    pub layer_target: Option<AssetRef>,
    pub layer_menu: Option<egui::Response>,
    pub references: Vec<&'a AssetRef>,
}

const ROW_HEIGHT: f32 = 26.0;
const DRAG_SCROLL_ROWS_PER_SECOND: f32 = 8.0;

pub(in crate::scene_view) fn matches_layer(
    query: &crate::list_ui::SearchQuery,
    reference: &AssetRef,
) -> bool {
    query.is_empty()
        || query.matches(&format!(
            "{} {}",
            kind_label(reference.parts().0),
            reference.as_str()
        ))
}

impl Layers {
    fn selection_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("一括操作", |ui| {
            ui.weak("編集画面だけに反映");
            ui.add_enabled_ui(!self.selected_roots.is_empty(), |ui| {
                ui.label(format!(
                    "選択した{}件（検索外も含む）",
                    self.selected_roots.len()
                ));
                for (label, shown) in [("表示する", true), ("非表示にする", false)] {
                    if ui.button(label).clicked() {
                        for reference in &self.selected_roots {
                            self.editor_visibility
                                .insert(reference.as_str().to_owned(), shown);
                        }
                        ui.close_menu();
                    }
                }
                for (label, locked) in [("位置・変形を固定", true), ("固定を解除", false)]
                {
                    if ui.button(label).clicked() {
                        for reference in &self.selected_roots {
                            if locked {
                                self.locked.insert(reference.clone());
                                self.drag_origins.remove(reference);
                            } else {
                                self.locked.remove(reference);
                            }
                        }
                        self.layer_drag = None;
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(
                    !self.editor_visibility.is_empty(),
                    egui::Button::new("全レイヤーの表示設定を戻す"),
                )
                .clicked()
            {
                self.editor_visibility.clear();
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    !self.locked.is_empty(),
                    egui::Button::new("全レイヤーの固定を解除"),
                )
                .clicked()
            {
                self.locked.clear();
                ui.close_menu();
            }
        });
    }

    pub(in crate::scene_view) fn clear_focus(&mut self) {
        self.layer_focus = None;
        self.layer_anchor = None;
        self.reveal_layer = None;
        self.visible_range = 0..0;
    }

    pub(in crate::scene_view) fn show<'a>(
        &mut self,
        ui: &mut egui::Ui,
        prepared: &'a PreparedDocument<'_>,
        visible: &BTreeSet<String>,
        scene: &SceneDocument,
        value: &Value,
    ) -> Interaction<'a> {
        self.selected_roots
            .retain(|reference| prepared.layout.nodes.contains_key(reference));
        self.locked
            .retain(|reference| prepared.layout.nodes.contains_key(reference));
        ui.horizontal_wrapped(|ui| {
            ui.strong("レイヤー");
            ui.label(format!("{}件選択", self.selected_roots.len()))
                .on_hover_text("Ctrl＋クリックで複数選択、Shift＋クリックで範囲選択");
            if ui
                .add_enabled(self.selected.is_some(), egui::Button::new("選択位置へ"))
                .on_hover_text("検索を解除し、選択中のレイヤーを一覧に表示")
                .clicked()
            {
                self.layer_search.clear();
                self.reveal_layer = self.selected.clone();
                self.visible_range = 0..0;
            }
            self.selection_menu(ui);
        });
        let search_changed = crate::list_ui::search(
            ui,
            "scene-layer-search",
            &mut self.layer_search,
            "種類・レイヤー名で検索",
            std::mem::take(&mut self.focus_layer_search),
            false,
        )
        .changed;
        let search = crate::list_ui::SearchQuery::new(&self.layer_search);
        if !search.is_empty() {
            self.layer_drag = None;
        }
        let selected = self.selected_roots.first().filter(|reference| {
            self.selected_roots.len() == 1
                && matches_layer(&search, reference)
                && !self.locked.contains(*reference)
        });
        let layer_edit = groups::layer_list_controls(ui, scene, value, selected);
        let reveal_after_edit = if layer_edit.as_ref().is_some_and(Result::is_ok) {
            selected.cloned()
        } else {
            None
        };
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
            .filter(|reference| matches_layer(&search, reference))
            .collect::<Vec<_>>();
        let mut layer_menu = None;
        let mut layer_target = None;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("scene-layers")
            .drag_to_scroll(false)
            .max_height((ui.available_height() - 66.0).max(32.0));
        if references.is_empty() && !search.is_empty() {
            ui.weak("一致するレイヤーがありません。");
        }
        if search_changed {
            scroll = scroll.vertical_scroll_offset(0.0);
        } else if let Some(reference) = self.reveal_layer.take()
            && let Some(index) = references.iter().position(|entry| **entry == reference)
            && !self.visible_range.contains(&index)
        {
            // Virtual rows are spaced by their height plus the vertical item spacing.
            let offset = index as f32 * (ROW_HEIGHT + ui.spacing().item_spacing.y);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll.show_rows(ui, ROW_HEIGHT, references.len(), |ui, range| {
            self.visible_range = range.clone();
            self.scroll_drag(ui);
            for &reference in &references[range] {
                let root =
                    layers.contains(reference) && prepared.layout.nodes[reference].owner.is_none();
                let (layer, grip, row_rect) = self.row(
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
                    && !self.locked.contains(reference)
                    && (layer.drag_started_by(egui::PointerButton::Primary)
                        || grip.drag_started_by(egui::PointerButton::Primary))
                {
                    self.layer_drag = Some(reference.clone());
                }
                if root && self.draw_drop_target(ui, reference, row_rect, &prepared.layout.layers) {
                    layer_target = Some(reference.clone());
                }
                if layer.secondary_clicked() || layer.context_menu_opened() {
                    layer_menu = Some(layer.clone());
                }
                if layer.clicked() || layer.secondary_clicked() {
                    self.select(ui, &layer, reference, root, &references, prepared);
                }
            }
        });
        self.reveal_layer = reveal_after_edit;

        Interaction {
            layer_edit,
            layer_target,
            layer_menu,
            references,
        }
    }

    fn scroll_drag(&self, ui: &egui::Ui) {
        if self.layer_drag.is_none() || !ui.input(|input| input.pointer.primary_down()) {
            return;
        }
        let bounds = ui.clip_rect();
        let Some(point) = ui
            .input(|input| input.pointer.interact_pos())
            .filter(|point| bounds.contains(*point))
        else {
            return;
        };
        let direction = if point.y < bounds.top() + ROW_HEIGHT {
            1.0
        } else if point.y > bounds.bottom() - ROW_HEIGHT {
            -1.0
        } else {
            return;
        };
        // Scroll distance = direction × row height × rows per second × frame time.
        let delta = direction
            * ROW_HEIGHT
            * DRAG_SCROLL_ROWS_PER_SECOND
            * ui.input(|input| input.stable_dt);
        ui.scroll_with_delta(egui::vec2(0.0, delta));
        ui.ctx().request_repaint();
    }

    fn draw_drop_target(
        &self,
        ui: &egui::Ui,
        reference: &AssetRef,
        row: egui::Rect,
        order: &[AssetRef],
    ) -> bool {
        let Some(from) = self.layer_drag.as_ref().filter(|from| *from != reference) else {
            return false;
        };
        let hit = row
            .expand2(egui::vec2(0.0, ui.spacing().item_spacing.y / 2.0))
            .intersect(ui.clip_rect());
        if !ui
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|point| hit.contains(point))
        {
            return false;
        }
        let (Some(from_index), Some(to_index)) = (
            order.iter().position(|entry| entry == from),
            order.iter().position(|entry| entry == reference),
        ) else {
            return false;
        };
        let y = if to_index > from_index {
            row.top()
        } else {
            row.bottom()
        };
        ui.painter().line_segment(
            [egui::pos2(row.left(), y), egui::pos2(row.right(), y)],
            egui::Stroke::new(2.0, egui::Color32::LIGHT_BLUE),
        );
        true
    }
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        reference: &AssetRef,
        shown: bool,
        root: bool,
        unfiltered: bool,
    ) -> (egui::Response, egui::Response, egui::Rect) {
        let (kind, name) = reference.parts();
        let selected =
            self.selected.as_ref() == Some(reference) || self.selected_roots.contains(reference);
        let row = ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [52.0, ROW_HEIGHT],
                    egui::Button::new(if shown { "表示" } else { "非表示" }),
                )
                .on_hover_text("編集画面の表示だけを切り替えます")
                .clicked()
            {
                self.editor_visibility
                    .insert(reference.as_str().to_owned(), !shown);
            }
            let locked = self.locked.contains(reference);
            if ui
                .add_sized(
                    [52.0, ROW_HEIGHT],
                    egui::Button::new(if locked { "固定" } else { "未固定" }).selected(locked),
                )
                .on_hover_text(if locked {
                    "ロック解除"
                } else {
                    "位置・変形をロック"
                })
                .clicked()
            {
                if locked {
                    self.locked.remove(reference);
                } else {
                    self.locked.insert(reference.clone());
                    self.drag_origins.remove(reference);
                    if self.layer_drag.as_ref() == Some(reference) {
                        self.layer_drag = None;
                    }
                }
            }
            let draggable = root && unfiltered && !self.locked.contains(reference);
            let grip = ui
                .add_enabled(draggable, egui::Button::new("≡").sense(egui::Sense::drag()))
                .on_hover_text("ドラッグでレイヤーを移動");
            let layer = ui
                .add_sized(
                    [ui.available_width(), ROW_HEIGHT],
                    egui::Button::new(format!(
                        "{}{}  {name}",
                        if root { "" } else { "  " },
                        kind_label(kind)
                    ))
                    .selected(selected)
                    .sense(if draggable {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    })
                    .wrap_mode(egui::TextWrapMode::Truncate),
                )
                .on_hover_text(reference.as_str());
            (layer, grip)
        });
        (row.inner.0, row.inner.1, row.response.rect)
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
        if root
            && layer.double_clicked()
            && self.selected_roots.len() == 1
            && !self.locked.contains(reference)
        {
            self.rename = reference.parts().1.to_owned();
            self.rename_open = true;
        }
        self.drag_origins.clear();
    }
}
