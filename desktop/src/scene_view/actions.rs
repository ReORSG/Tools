mod menu;
use super::*;
use scene_logic::document::PreparedDocument;
use std::collections::BTreeSet;
#[derive(Default)]
pub(super) struct Editing {
    pub(super) nudge_session: Option<(egui::Key, egui::Id, Vec<AssetRef>)>,
    pub(super) nudge_repeat: bool,

    pub(super) layers: layers::Layers,
    pub(super) uv_editor: uv_editor::UvEditor,
    pub(super) source_editor: source_editor::SourceEditor,
    pub(super) window_editor: window_editor::WindowEditor,
    pub(super) transition_editor: transition_editor::TransitionEditor,
    pub(super) text_editor: text_editor::TextEditor,
    pub(super) event_editor: event_editor::EventEditor,
    pub(super) background_editor: background_editor::BackgroundEditor,
    pub(super) clipboard: Option<clipboard::Clipboard>,
    pub(super) group_panel: groups::GroupPanel,
    pub(super) create_name: String,
    pub(super) create_path: String,
    pub(super) create_key: String,
    pub(super) create_kind: usize,
    pub(super) create_mode: creation::Mode,
    pub(super) create_group: String,
    pub(super) create_count: u64,
    pub(super) create_initial: u64,
    pub(super) create_sprite: String,
    pub(super) create_picker: material_picker::MaterialPicker,
    pub(super) add_open: bool,
    pub(super) create_position: Option<[f64; 2]>,
    pub(super) groups_open: bool,
}
pub(super) struct Keys {
    pub select_all: bool,
    pub copy: bool,
    pub paste: bool,
    pub delete: bool,
}
pub(super) struct Actions<'a, 'scene> {
    pub editor: &'a mut Editing,
    pub scene: &'a SceneDocument,
    pub prepared: &'a PreparedDocument<'scene>,
    pub visible: &'a BTreeSet<String>,
    pub response: &'a egui::Response,
    pub draft: &'a mut details::Draft,
    pub status: &'a mut String,
}

impl Actions<'_, '_> {
    fn copy(&mut self, ui: &egui::Ui) {
        match clipboard::Clipboard::capture(self.scene, &self.editor.layers.selected_roots) {
            Ok(clipboard) => {
                self.editor.clipboard = Some(clipboard);
                // A nonempty system clipboard lets eframe deliver the native Paste event.
                ui.ctx().copy_text(
                    self.editor
                        .layers
                        .selected_roots
                        .iter()
                        .map(AssetRef::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                self.response.request_focus();
            }
            Err(error) => *self.status = error,
        }
    }
    fn apply_paste(&mut self, result: Result<(SceneDocument, BTreeSet<AssetRef>), String>) {
        match result.and_then(|(next, selection)| {
            Ok((scene::edited_value(&self.draft.value, next)?, selection))
        }) {
            Ok((next, selection)) => {
                self.draft.value = next;
                self.editor.layers.selected = selection.last().cloned();
                self.editor.layers.selected_roots = selection;
                self.draft.changed = true;
                self.response.request_focus();
            }
            Err(error) => *self.status = error,
        }
    }
    pub(super) fn duplicate(&mut self) {
        let result = clipboard::Clipboard::capture(self.scene, &self.editor.layers.selected_roots)
            .and_then(|mut clipboard| clipboard.paste(self.scene));
        self.apply_paste(result);
    }
    fn paste(&mut self) -> bool {
        let Some(clipboard) = self.editor.clipboard.as_mut() else {
            return false;
        };
        let result = clipboard.paste(self.scene);
        self.apply_paste(result);
        true
    }
    fn delete(&mut self, selection: Option<&BTreeSet<AssetRef>>) {
        let selection = selection.unwrap_or(&self.editor.layers.selected_roots);
        match self
            .scene
            .delete_assets(
                selection,
                &groups::initial_choices(&self.draft.value, selection),
            )
            .map_err(|error| format!("{error:?}"))
            .and_then(|next| scene::edited_value(&self.draft.value, next))
        {
            Ok(next) => {
                self.draft.value = next;
                self.editor.layers.selected = None;
                self.editor.layers.selected_roots.clear();
                self.draft.changed = true;
            }
            Err(error) => *self.status = error,
        }
    }
    pub(super) fn rename(&mut self, ui: &egui::Ui, shortcuts: bool) {
        if let Some(reference) = self.editor.layers.selected.clone() {
            if shortcuts
                && self.editor.layers.selected_roots.len() <= 1
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
            {
                self.editor.layers.rename = reference.parts().1.to_owned();
                self.editor.layers.rename_open = true;
            }
            if self.editor.layers.rename_open {
                let response =
                    egui::Modal::new(egui::Id::new("scene-rename")).show(ui.ctx(), |ui| {
                        ui.heading("名前を変更");
                        ui.text_edit_singleline(&mut self.editor.layers.rename);
                        ui.button("適用").clicked()
                    });
                if response.inner {
                    match self
                        .scene
                        .rename_asset(&reference, &self.editor.layers.rename)
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|next| scene::edited_value(&self.draft.value, next))
                    {
                        Ok(next) => {
                            self.draft.value = next;
                            self.draft.changed = true;
                            self.editor.layers.rename_open = false;
                            self.editor.layers.selected = None;
                            self.editor.layers.selected_roots.clear();
                        }
                        Err(error) => *self.status = error,
                    }
                } else if response.should_close() {
                    self.editor.layers.rename_open = false;
                }
            }
        }
    }
    fn arrows(&mut self, ui: &mut egui::Ui) {
        let movable = self
            .editor
            .layers
            .selected_roots
            .iter()
            .chain(self.editor.layers.selected.iter())
            .any(|reference| {
                self.visible.contains(reference.as_str())
                    && self
                        .prepared
                        .layout
                        .nodes
                        .get(reference)
                        .is_some_and(|node| {
                            node.data["px"].is_number() && node.data["py"].is_number()
                        })
            });
        for (label, direction) in [
            ("←", [-1.0, 0.0]),
            ("↑", [0.0, 1.0]),
            ("↓", [0.0, -1.0]),
            ("→", [1.0, 0.0]),
        ] {
            if ui
                .add_enabled(movable, egui::Button::new(label))
                .on_hover_text("1px移動（Shift併用で10px）")
                .clicked()
            {
                let references: Vec<_> = if self.editor.layers.selected_roots.is_empty() {
                    self.editor.layers.selected.iter().collect()
                } else {
                    self.editor.layers.selected_roots.iter().collect()
                };
                let references: Vec<_> = references
                    .into_iter()
                    .filter(|reference| self.visible.contains(reference.as_str()))
                    .collect();
                match shortcuts::move_assets(
                    &self.draft.value,
                    &self.prepared.layout,
                    &references,
                    direction,
                    ui.input(|input| input.modifiers.shift),
                ) {
                    Ok(next) => {
                        self.draft.value = next;
                        self.draft.changed = true;
                        self.response.request_focus();
                        shortcuts::lock_arrow_focus(ui.ctx(), self.response.id);
                    }
                    Err(error) => *self.status = error,
                }
            }
        }
    }
    pub(super) fn bar(&mut self, ui: &mut egui::Ui, references: &[&AssetRef], keys: Keys) {
        let Keys {
            select_all,
            copy,
            paste,
            delete,
        } = keys;
        ui.horizontal_wrapped(|ui| {
            self.arrows(ui);
            if ui.button("全選択").clicked() || select_all {
                let listed = self
                    .editor
                    .layers
                    .layer_focus
                    .is_some_and(|id| ui.ctx().memory(|memory| memory.has_focus(id)));
                self.editor.layers.selected_roots = self
                    .prepared
                    .layout
                    .layers
                    .iter()
                    .filter(|reference| self.prepared.layout.nodes[*reference].owner.is_none())
                    .filter(|reference| {
                        if listed {
                            references.contains(reference)
                        } else {
                            self.visible.contains(reference.as_str())
                        }
                    })
                    .cloned()
                    .collect();
                self.editor.layers.selected = self.editor.layers.selected_roots.last().cloned();
                self.response.request_focus();
            }
            if (ui
                .add_enabled(
                    !self.editor.layers.selected_roots.is_empty(),
                    egui::Button::new("コピー"),
                )
                .clicked()
                || copy)
                && !self.editor.layers.selected_roots.is_empty()
            {
                self.copy(ui);
            }
            if ui
                .add_enabled(
                    self.editor.clipboard.is_some(),
                    egui::Button::new("貼り付け"),
                )
                .clicked()
                || paste
            {
                self.paste();
            }
            if (ui
                .add_enabled(
                    !self.editor.layers.selected_roots.is_empty(),
                    egui::Button::new("削除"),
                )
                .clicked()
                || delete)
                && !self.editor.layers.selected_roots.is_empty()
                && rfd::MessageDialog::new()
                    .set_title("配置要素の削除")
                    .set_description(format!(
                        "{}件の配置要素を削除しますか？",
                        self.editor.layers.selected_roots.len()
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                self.delete(None);
            }
        });
    }
}

impl Actions<'_, '_> {
    pub(super) fn execute(
        &mut self,
        ui: &mut egui::Ui,
        shortcuts: bool,
        references: &[&AssetRef],
        layer_menu: Option<&egui::Response>,
        view: Viewport,
        document: &Document,
    ) {
        let select_all =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
        let (copy, paste) = if shortcuts {
            shortcuts::clipboard_events(ui)
        } else {
            (false, false)
        };
        let delete = shortcuts
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });

        self.nudge(ui, shortcuts);
        let duplicate =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D));

        if duplicate && !self.editor.layers.selected_roots.is_empty() {
            self.duplicate();
        }
        self.bar(
            ui,
            references,
            Keys {
                select_all,
                copy,
                paste,
                delete,
            },
        );
        self.rename(ui, shortcuts);
        self.context_menu(layer_menu, view, document);
    }
    fn nudge(&mut self, ui: &egui::Ui, shortcuts: bool) {
        let focus = ui.ctx().memory(|memory| memory.focused());
        let nudge_selection: Vec<_> = if self.editor.layers.selected_roots.is_empty() {
            self.editor.layers.selected.iter().cloned().collect()
        } else {
            self.editor.layers.selected_roots.iter().cloned().collect()
        };
        if self
            .editor
            .nudge_session
            .as_ref()
            .is_some_and(|(key, id, selection)| {
                !shortcuts
                    || focus != Some(*id)
                    || selection != &nudge_selection
                    || !ui.input(|input| input.key_down(*key))
            })
        {
            self.editor.nudge_session = None;
        }
        if shortcuts
            && let Some((key, repeat, result)) = shortcuts::nudge(
                ui,
                &self.draft.value,
                &self.prepared.layout,
                &self.editor.layers.selected_roots,
                self.editor.layers.selected.as_ref(),
                self.visible,
            )
        {
            let continuing =
                self.editor
                    .nudge_session
                    .as_ref()
                    .is_some_and(|(previous, id, selection)| {
                        *previous == key && Some(*id) == focus && selection == &nudge_selection
                    });
            if !repeat || continuing {
                match result {
                    Ok(next) => {
                        self.draft.value = next;
                        self.draft.changed = true;
                        self.editor.nudge_repeat = repeat && continuing;
                        self.editor.nudge_session = focus.map(|id| (key, id, nudge_selection));
                    }
                    Err(error) => *self.status = error,
                }
            }
        }
    }
}
