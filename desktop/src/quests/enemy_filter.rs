use eframe::egui;
use std::collections::BTreeSet;

const BAND_SIZE: u64 = 1000;

pub(super) fn matches(selected: Option<u64>, id: u64) -> bool {
    // The start of the band containing ID is floor(ID / 1000) * 1000.
    selected.is_none_or(|start| start == band_start(id))
}

fn band_start(id: u64) -> u64 {
    id / BAND_SIZE * BAND_SIZE
}

#[derive(Default)]
pub(super) struct Index {
    bands: BTreeSet<u64>,
    matches: Vec<usize>,
    filter: Option<(Option<u64>, String)>,
}

impl Index {
    pub fn refresh(&mut self, ids: impl Iterator<Item = u64>) {
        self.bands = ids.map(band_start).collect();
        self.filter = None;
        self.matches.clear();
    }

    pub fn rows<'a>(
        &mut self,
        band: Option<u64>,
        query: &str,
        entries: impl Iterator<Item = (u64, &'a str)>,
    ) -> &[usize] {
        if !self
            .filter
            .as_ref()
            .is_some_and(|(previous, text)| *previous == band && text == query)
        {
            self.filter = Some((band, query.to_owned()));
            let query = crate::list_ui::SearchQuery::new(query);
            self.matches.clear();
            self.matches
                .extend(entries.enumerate().filter_map(|(index, (id, name))| {
                    (matches(band, id)
                        && (query.is_empty() || query.matches(&format!("{id} {name}"))))
                    .then_some(index)
                }));
        }
        &self.matches
    }

    pub fn show(&self, ui: &mut egui::Ui, selected: &mut Option<u64>) -> bool {
        let bands = &self.bands;
        let previous = *selected;
        if selected.is_some_and(|start| !bands.contains(&start)) {
            *selected = None;
        }
        egui::ComboBox::from_id_salt("quest-enemy-id-band")
            .selected_text(
                selected.map_or_else(|| "すべての番台".into(), |start| format!("{start}番台")),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(selected, None, "すべての番台");
                for &start in bands {
                    ui.selectable_value(selected, Some(start), format!("{start}番台"));
                }
            });
        *selected != previous
    }
}
