use eframe::egui;
use tools_desktop::{Document, master};

#[derive(Default)]
pub struct MasterEditor {
    selected: usize,
}

impl MasterEditor {
    pub fn show(&mut self, ui: &mut egui::Ui, document: &mut Document, status: &mut String) {
        let Some(columns) = master::columns(document.editor) else {
            return;
        };
        let Ok(mut rows) = master::rows(document.editor, document.text.as_bytes()) else {
            return;
        };
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(format!("Rows: {}", rows.len()));
            if !rows.is_empty() {
                ui.add(
                    egui::DragValue::new(&mut self.selected)
                        .range(0..=rows.len() - 1)
                        .prefix("Row index: "),
                );
            }
            if ui
                .add_enabled(document.writable(), egui::Button::new("Add row"))
                .clicked()
            {
                rows.push(vec![String::new(); columns.len()]);
                self.selected = rows.len() - 1;
                changed = true;
            }
            if ui
                .add_enabled(
                    document.writable() && !rows.is_empty(),
                    egui::Button::new("Delete row"),
                )
                .clicked()
            {
                rows.remove(self.selected);
                self.selected = self.selected.min(rows.len().saturating_sub(1));
                changed = true;
            }
        });
        if let Some(row) = rows.get_mut(self.selected) {
            egui::Grid::new("master-fields")
                .num_columns(2)
                .show(ui, |ui| {
                    for (column, cell) in columns.iter().zip(row) {
                        ui.label(*column);
                        changed |= ui
                            .add_enabled(document.writable(), egui::TextEdit::singleline(cell))
                            .changed();
                        ui.end_row();
                    }
                });
        }
        if changed {
            match tools_core::csv::encode(columns, &rows, false, false, tools_core::csv::MAX_BYTES)
            {
                Ok(text) => {
                    document.text = text;
                    status.clear();
                }
                Err(error) => *status = error,
            }
        }
    }
}
