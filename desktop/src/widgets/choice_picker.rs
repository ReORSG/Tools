use crate::list_ui::{self, Item, ListState, Options, SearchQuery};
use eframe::egui;

#[derive(Clone, Default)]
struct State {
    query: String,
    list: ListState,
}

/// A bounded choice list with search and keyboard navigation for large catalogues.
pub(crate) fn choose(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    selected: Option<&str>,
    items: &[Item<'_>],
    width: f32,
) -> Option<String> {
    choose_iter(ui, id, label, selected, items.iter().copied(), width)
}

pub(crate) fn choose_iter<'a>(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    selected: Option<&str>,
    items: impl Iterator<Item = Item<'a>>,
    width: f32,
) -> Option<String> {
    let state_id = ui.make_persistent_id(("choice-picker", id));
    let response = egui::ComboBox::from_id_salt(id)
        .selected_text(label)
        .width(width.max(1.0))
        .truncate()
        .height(380.0)
        .close_behavior(egui::popup::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let previous = ui.data_mut(|data| data.get_temp::<State>(state_id));
            let autofocus = previous.is_none();
            let mut state = previous.unwrap_or_default();
            let search = list_ui::search(
                ui,
                "choice-search",
                &mut state.query,
                "検索",
                autofocus,
                true,
            );
            let query = SearchQuery::new(&state.query);
            let filtered: Vec<_> = items
                .filter(|item| query.matches(item.label) || query.matches(item.key))
                .collect();
            ui.label(format!("{}件", filtered.len()));
            let result = state.list.show_indexed(
                ui,
                filtered.len(),
                |index| filtered[index],
                selected,
                &search,
                Options {
                    id: "choice-results",
                    row_height: 26.0,
                    max_height: Some(280.0),
                    select_on_move: false,
                    reveal: false,
                },
            );
            if result.is_some() {
                ui.memory_mut(|memory| memory.close_popup());
            } else {
                ui.data_mut(|data| data.insert_temp(state_id, state));
            }
            result
        });
    let opened = response.inner.is_some();
    let result = response.inner.flatten();
    if !opened || result.is_some() {
        ui.data_mut(|data| data.remove::<State>(state_id));
    }
    result
}
