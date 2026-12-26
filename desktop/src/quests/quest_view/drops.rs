use eframe::egui;
use serde_json::{Value, json};

#[derive(Default)]
pub(super) struct DropEditor {
    all_waves: bool,
    item: String,
    percent: String,
    add_missing: bool,
    count: String,
    preview: Option<(Value, Value)>,
}

impl DropEditor {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: &mut Value,
        wave: &str,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        egui::CollapsingHeader::new("Drop一括編集").default_open(true).show(ui, |ui| {
            ui.checkbox(&mut self.all_waves, "全Wave");
            use crate::widgets::numeric_input::{Step, edit_text};
            edit_text(ui, &mut self.item, Step::Unsigned, |field| field.hint_text("Item ID（空欄は全Item）"));
            edit_text(ui, &mut self.percent, Step::Hundredth, |field| field.hint_text("重み ×100"));
            ui.checkbox(&mut self.add_missing, "対象Itemの不足を追加");
            if self.add_missing {
                edit_text(ui, &mut self.count, Step::Unsigned, |field| field.hint_text("追加時の個数"));
            }
            let request = json!({"document":document,"scope":if self.all_waves {"quest"} else {"wave"},
                "current_wave":wave,"item_text":self.item,"percent_text":self.percent,
                "add_missing":self.add_missing,"count_text":self.count,"apply":false});
            if ui.button("変更内容を確認").clicked() {
                match tools_core::dispatch::invoke(&json!({"operation":"quest.editor_drop_batch","input":request})) {
                    Ok(plan) => { self.preview = Some((request.clone(), plan)); status.clear(); }
                    Err(error) => { self.preview = None; *status = error; }
                }
            }
            if let Some((previous, plan)) = &self.preview {
                ui.label(format!("{}件", plan["total"]));
                if let Some(changes) = plan["changes"].as_array() {
                    egui::ScrollArea::vertical().id_salt("drop-changes").max_height(160.0)
                        .show_rows(ui, 20.0, changes.len(), |ui, range| {
                            for change in &changes[range] { ui.label(change.to_string()); }
                        });
                }
                if ui.add_enabled(previous == &request, egui::Button::new("反映")).clicked() {
                    let mut confirmed = request;
                    confirmed["apply"] = json!(true);
                    match tools_core::dispatch::invoke(&json!({"operation":"quest.editor_drop_batch","input":confirmed})) {
                        Ok(result) => { *document = result["document"].clone(); changed = true; self.preview = None; status.clear(); }
                        Err(error) => *status = error,
                    }
                }
            }
        });
        changed
    }
}
