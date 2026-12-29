use eframe::egui;
use std::ops::Range;

pub use tools_core::SearchQuery;

pub fn matches_search(text: &str, query: &str) -> bool {
    SearchQuery::new(query).matches(text)
}

pub fn path_label(ui: &mut egui::Ui, path: &str) {
    ui.add(egui::Label::new(path).wrap_mode(egui::TextWrapMode::Truncate))
        .on_hover_text(path);
}

/// Keep navigation labels on a single line even when the parent panel is narrow.
pub fn navigation_row(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    tooltip: &str,
) -> egui::Response {
    ui.add_sized(
        [ui.available_width().max(1.0), ui.spacing().interact_size.y],
        egui::Button::new(label)
            .selected(selected)
            .wrap_mode(egui::TextWrapMode::Truncate),
    )
    .on_hover_text(tooltip)
}

/// Draw each ancestor as a directly selectable, non-wrapping path segment.
pub fn folder_path(ui: &mut egui::Ui, path: &str, root: &str) -> Option<String> {
    let mut destination = None;
    egui::ScrollArea::horizontal()
        .id_salt("folder-breadcrumb")
        .stick_to_right(true)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut prefix = root.to_owned();
                if ui
                    .add(egui::Button::new(root).wrap_mode(egui::TextWrapMode::Extend))
                    .clicked()
                {
                    destination = Some(prefix.clone());
                }
                for component in path
                    .strip_prefix(root)
                    .unwrap_or(path)
                    .trim_start_matches('/')
                    .split('/')
                    .filter(|part| !part.is_empty())
                {
                    prefix.push('/');
                    prefix.push_str(component);
                    ui.label("/");
                    if ui
                        .add(egui::Button::new(component).wrap_mode(egui::TextWrapMode::Extend))
                        .on_hover_text(&prefix)
                        .clicked()
                    {
                        destination = Some(prefix.clone());
                    }
                }
            });
        });
    destination
}

pub struct Search {
    pub response: egui::Response,
    pub changed: bool,
    down: bool,
    pub enter: bool,
}

pub fn search(
    ui: &mut egui::Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    autofocus: bool,
    enter_selects: bool,
) -> Search {
    let previous = text.clone();
    let id = ui.make_persistent_id(id);
    let (down, enter) = if ui.memory(|memory| memory.has_focus(id)) {
        ui.input_mut(|input| {
            if !text.is_empty() && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                text.clear();
            }
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                enter_selects && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        })
    } else {
        (false, false)
    };
    let response = ui
        .horizontal(|ui| {
            let width = (ui.available_width() - 50.0).max(1.0);
            let response = ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .hint_text(hint)
                    .desired_width(width),
            );
            if ui
                .add_enabled(!text.is_empty(), egui::Button::new("解除"))
                .clicked()
            {
                text.clear();
                response.request_focus();
            }
            response
        })
        .inner;
    if autofocus {
        response.request_focus();
    }
    Search {
        response,
        down,
        enter,
        changed: *text != previous,
    }
}

#[derive(Clone, Copy)]
pub struct Item<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub tooltip: &'a str,
}

pub struct Options<'a> {
    pub id: &'a str,
    pub row_height: f32,
    pub max_height: Option<f32>,
    pub select_on_move: bool,
    pub reveal: bool,
}

#[derive(Clone, Default)]
pub struct ListState {
    focused: Option<String>,
    focused_index: Option<usize>,
    focus_id: Option<egui::Id>,
    visible: Range<usize>,
}

impl ListState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        items: &[Item<'_>],
        selected: Option<&str>,
        search: &Search,
        options: Options<'_>,
    ) -> Option<String> {
        self.show_indexed(
            ui,
            items.len(),
            |index| Item {
                key: items[index].key,
                label: items[index].label,
                tooltip: items[index].tooltip,
            },
            selected,
            search,
            options,
        )
    }

    pub fn show_indexed<'a>(
        &mut self,
        ui: &mut egui::Ui,
        count: usize,
        item_at: impl Fn(usize) -> Item<'a>,
        selected: Option<&str>,
        search: &Search,
        options: Options<'_>,
    ) -> Option<String> {
        if count == 0 {
            self.visible = 0..0;
            ui.label("該当する項目がありません。");
            return None;
        }
        let position = |key| (0..count).find(|index| item_at(*index).key == key);
        let mut activate = search.enter.then_some(0);
        let mut focus = (search.down || search.enter).then_some(0);
        if self
            .focus_id
            .is_some_and(|id| ui.memory(|memory| memory.has_focus(id)))
        {
            let current = self
                .focused_index
                .filter(|index| {
                    *index < count && self.focused.as_deref() == Some(item_at(*index).key)
                })
                .or_else(|| self.focused.as_deref().and_then(position))
                .or_else(|| selected.and_then(position))
                .unwrap_or(0);
            let last = count - 1;
            let page = if options.select_on_move {
                50
            } else {
                self.visible.len().max(1)
            };
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                if current == 0 {
                    search.response.request_focus();
                } else {
                    focus = Some(current - 1);
                }
            } else {
                focus = [
                    (egui::Key::ArrowDown, (current + 1).min(last)),
                    (egui::Key::PageUp, current.saturating_sub(page)),
                    (egui::Key::PageDown, (current + page).min(last)),
                    (egui::Key::Home, 0),
                    (egui::Key::End, last),
                ]
                .into_iter()
                .find_map(|(key, index)| {
                    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
                        .then_some(index)
                });
            }
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                activate = Some(current);
            }
        }
        if options.select_on_move && focus.is_some() {
            activate = focus;
        }
        if options.reveal {
            focus = selected.and_then(position).or(focus);
        }
        let mut area = egui::ScrollArea::vertical().id_salt(options.id);
        if let Some(height) = options.max_height {
            area = area.max_height(height);
        }
        if search.changed && focus.is_none() {
            area = area.vertical_scroll_offset(0.0);
        }
        if let Some(index) = focus.filter(|index| !self.visible.contains(index)) {
            let first = if index < self.visible.start {
                index
            } else {
                index.saturating_sub(self.visible.len().saturating_sub(1))
            };
            // Scroll offset = first visible row × (row height + row spacing).
            area = area.vertical_scroll_offset(
                first as f32 * (options.row_height + ui.spacing().item_spacing.y),
            );
        }
        area.show_rows(ui, options.row_height, count, |ui, range| {
            self.visible = range.clone();
            for index in range {
                let item = item_at(index);
                let response = ui
                    .push_id(item.key, |ui| {
                        ui.add_sized(
                            [ui.available_width(), options.row_height],
                            egui::Button::new(item.label)
                                .selected(selected == Some(item.key))
                                .wrap_mode(egui::TextWrapMode::Truncate),
                        )
                    })
                    .inner
                    .on_hover_text(item.tooltip);
                if focus == Some(index) || response.clicked() {
                    response.request_focus();
                }
                if response.has_focus() || focus == Some(index) || response.clicked() {
                    self.focused = Some(item.key.to_owned());
                    self.focused_index = Some(index);
                    self.focus_id = Some(response.id);
                    ui.memory_mut(|memory| {
                        memory.set_focus_lock_filter(
                            response.id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                }
                if response.clicked() {
                    activate = Some(index);
                }
            }
        });
        activate.map(|index| item_at(index).key.to_owned())
    }
}
