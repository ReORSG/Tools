use crate::scene_view::{
    AssetRef, Value, egui,
    properties::{material_picker, uv_editor},
    scene,
};
use scene_logic::{asset::PathUse, edit::Kind, uv::TextureSize};
use serde_json::json;

#[derive(Default)]
pub(in crate::scene_view) struct SourceEditor {
    requested: bool,
    draft: Option<Draft>,
    picker: material_picker::MaterialPicker,
    browser_slot: Option<(String, String, String)>,
    uv: uv_editor::UvEditor,
}

struct Draft {
    reference: AssetRef,
    value: Value,
    slot: String,
    legacy_both: bool,
    rendered: Option<Value>,
    previews: Vec<egui::TextureHandle>,
    error: String,
}

impl SourceEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.requested || self.draft.is_some()
    }

    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        reference: &AssetRef,
        record: &mut Value,
        status: &mut String,
    ) -> bool {
        let kind = reference.parts().0;
        if !matches!(
            kind,
            Kind::Image | Kind::Button | Kind::Toggle | Kind::Cycle | Kind::Window
        ) {
            return false;
        }
        if std::mem::take(&mut self.requested) || ui.button("素材・UVを編集").clicked() {
            let mut slots = Vec::new();
            material_picker::source_slots(record, "", &mut slots);
            let Some(slot) = slots.into_iter().next() else {
                *status = "素材が未設定です。".into();
                return false;
            };
            self.draft = Some(Draft {
                reference: reference.clone(),
                value: record.clone(),
                slot,
                legacy_both: ["idle", "on push"]
                    .iter()
                    .any(|state| record["state"][*state]["edge_layout"]["mode"] == "both"),
                rendered: None,
                previews: Vec::new(),
                error: String::new(),
            });
            self.picker.close();
            self.browser_slot = None;
            self.uv = Default::default();
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        if draft.reference != *reference {
            self.draft = None;
            self.picker.close();
            self.browser_slot = None;
            self.uv = Default::default();
            return false;
        }
        let response =
            egui::Modal::new(egui::Id::new("scene-source-editor")).show(ui.ctx(), |ui| {
                let screen = ui.ctx().screen_rect();
                let width = (screen.width() - 48.0).clamp(1.0, 1050.0);
                ui.set_width(width);
                ui.heading(if kind == Kind::Button {
                    "ボタンの画像設定"
                } else if kind == Kind::Cycle {
                    "循環ボタンの状態を編集"
                } else {
                    "素材・UVを編集"
                });
                let uv_valid = egui::ScrollArea::vertical()
                    .id_salt("source-editor-body")
                    .max_height((screen.height() - 130.0).max(1.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        draft.show_workspace(
                            ui,
                            root,
                            kind,
                            &mut self.picker,
                            &mut self.browser_slot,
                            &mut self.uv,
                        )
                    })
                    .inner;
                ui.horizontal(|ui| {
                    (
                        ui.add_enabled(
                            uv_valid && draft.error.is_empty() && !draft.previews.is_empty(),
                            egui::Button::new("適用"),
                        )
                        .clicked(),
                        ui.button("キャンセル").clicked(),
                    )
                })
                .inner
            });
        if response.inner.0 {
            *record = draft.candidate(kind);
            self.draft = None;
            self.browser_slot = None;
            self.uv = Default::default();
            status.clear();
            return true;
        }
        if response.inner.1 || response.should_close() {
            self.draft = None;
            self.picker.close();
            self.browser_slot = None;
            self.uv = Default::default();
        }
        false
    }
}

fn image_part(record: &Value) -> Value {
    Value::Object(
        ["file", "uv", "source"]
            .into_iter()
            .filter_map(|key| record.get(key).map(|value| (key.into(), value.clone())))
            .collect(),
    )
}

impl Draft {
    fn show_workspace(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        kind: Kind,
        picker: &mut material_picker::MaterialPicker,
        browser_slot: &mut Option<(String, String, String)>,
        uv: &mut uv_editor::UvEditor,
    ) -> bool {
        if kind == Kind::Button {
            self.show_button_configuration(ui, root, kind);
        }
        if kind == Kind::Cycle {
            self.edit_cycle_states(ui);
        } else {
            self.select_slot(ui);
        }
        if kind == Kind::Button
            && let Some(left) = self.slot.strip_suffix("/edge_layout/right")
            && ui.button("左端と同じ画像から選ぶ").clicked()
            && let Some(source) = self.value.pointer(left).map(image_part)
            && let Some(right) = self.value.pointer_mut(&self.slot)
        {
            *right = source;
            *browser_slot = None;
            *uv = Default::default();
        }
        let mut valid = true;
        if let Some(slot) = self.value.pointer_mut(&self.slot) {
            let selection = |slot: &Value| {
                let current = slot["file"]
                    .as_str()
                    .or_else(|| slot["source"]["plist"].as_str())
                    .unwrap_or_default();
                (
                    self.slot.clone(),
                    current.to_owned(),
                    slot["source"]["sprite"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                )
            };
            let current = selection(slot);
            if browser_slot.as_ref() != Some(&current) {
                picker.begin_source_browser(root, kind, &current.1, &current.2);
                *browser_slot = Some(current);
            }
            if let Some(choice) = picker.show_source_browser(ui, root) {
                match material_picker::replace_slot(slot, kind, &choice) {
                    Ok(()) => *browser_slot = Some(selection(slot)),
                    Err(error) => self.error = error,
                }
            }
            valid = uv.show_inline(ui, root, &self.slot, slot, kind == Kind::Button)
                && picker.source_selection_matches(slot);
        }
        if kind == Kind::Cycle {
            self.show_cycle_uv_copy(ui, valid);
        } else if matches!(kind, Kind::Button | Kind::Toggle)
            && self.value.get("press_scale").is_none()
            && ui
                .add_enabled(valid, egui::Button::new("現在のUV範囲を他の状態へコピー"))
                .clicked()
        {
            self.copy_uv();
        }
        self.update_preview(ui.ctx(), root, kind);
        if matches!(kind, Kind::Toggle | Kind::Window)
            || kind != Kind::Button
                && self
                    .value
                    .pointer(&self.slot)
                    .is_some_and(|slot| slot.get("file").is_none())
        {
            self.show_completed_preview(ui, kind);
        }
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
        }
        if kind == Kind::Cycle
            && scene_logic::document::cycle_states(&self.value, PathUse::Runtime).is_err()
        {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "状態名は空欄や重複を避け、各状態に画像を設定してください。",
            );
            return false;
        }
        valid
    }

    fn cycle_index(&self) -> usize {
        self.slot
            .strip_prefix("/states/")
            .and_then(|slot| slot.strip_suffix("/image"))
            .and_then(|index| index.parse().ok())
            .unwrap_or(0)
    }

    fn edit_cycle_states(&mut self, ui: &mut egui::Ui) {
        let index = self.cycle_index();
        let Some(states) = self.value["states"]
            .as_array_mut()
            .filter(|states| !states.is_empty())
        else {
            return;
        };
        let mut selected = index.min(states.len() - 1);
        egui::ComboBox::from_id_salt("cycle-state")
            .selected_text(states[selected]["name"].as_str().unwrap_or("状態"))
            .show_ui(ui, |ui| {
                for (index, state) in states.iter().enumerate() {
                    ui.selectable_value(
                        &mut selected,
                        index,
                        format!(
                            "{}  {}",
                            index + 1,
                            state["name"].as_str().unwrap_or_default()
                        ),
                    );
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("状態を追加").clicked() {
                let name = (1..)
                    .map(|n| format!("state{n}"))
                    .find(|name| states.iter().all(|state| state["name"] != name.as_str()))
                    .unwrap();
                states.push(json!({"name":name,"image":states[selected]["image"].clone()}));
                selected = states.len() - 1;
            }
            if ui
                .add_enabled(selected > 0, egui::Button::new("前へ"))
                .clicked()
            {
                states.swap(selected, selected - 1);
                selected -= 1;
            }
            if ui
                .add_enabled(selected + 1 < states.len(), egui::Button::new("後へ"))
                .clicked()
            {
                states.swap(selected, selected + 1);
                selected += 1;
            }
            if ui
                .add_enabled(states.len() > 2, egui::Button::new("状態を削除"))
                .clicked()
            {
                states.remove(selected);
                selected = selected.min(states.len() - 1);
            }
        });
        self.slot = format!("/states/{selected}/image");
        let mut name = states[selected]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        ui.horizontal(|ui| {
            ui.label("状態名");
            if ui.text_edit_singleline(&mut name).changed() {
                states[selected]["name"] = json!(name);
            }
        });
        ui.collapsing("状態の表示イベント", |ui| {
            let mut events = states[selected]
                .get("events")
                .cloned()
                .unwrap_or_else(|| json!([]));
            if crate::json_editor::show(ui, &mut events, ui.id().with(("cycle-events", selected))) {
                states[selected]["events"] = events;
            }
        });
    }

    fn show_button_configuration(&mut self, ui: &mut egui::Ui, root: &std::path::Path, kind: Kind) {
        if ui.available_width() >= 620.0 {
            ui.columns(2, |columns| {
                columns[0].strong("ボタンの構成");
                self.button_fields(&mut columns[0], root);
                self.update_preview(columns[0].ctx(), root, kind);
                columns[1].strong("完成プレビュー");
                self.show_completed_preview(&mut columns[1], kind);
            });
        } else {
            self.button_fields(ui, root);
            self.update_preview(ui.ctx(), root, kind);
            self.show_completed_preview(ui, kind);
        }
        ui.separator();
    }

    fn show_completed_preview(&self, ui: &mut egui::Ui, kind: Kind) {
        let size = self
            .previews
            .iter()
            .fold(egui::Vec2::ZERO, |size, texture| {
                let [w, h] = texture.size();
                size.max(egui::vec2(w as f32, h as f32))
            });
        if size.x == 0.0 || size.y == 0.0 {
            return;
        }
        // Use one fit factor for both states, so their relative sizes remain visible.
        let width = (ui.available_width() - 16.0).max(1.0) / self.previews.len() as f32;
        let factor = (width / size.x).min(80.0 / size.y).min(6.0);
        ui.horizontal(|ui| {
            for (index, texture) in self.previews.iter().enumerate() {
                ui.vertical(|ui| {
                    if matches!(kind, Kind::Button | Kind::Toggle) {
                        ui.label(match (kind, index) {
                            (Kind::Button, 0) => "押下前",
                            (Kind::Button, _) => "押下中",
                            (_, 0) => "OFF",
                            _ => "ON",
                        });
                    }
                    let [w, h] = texture.size();
                    let press = if index == 1 {
                        self.value["press_scale"].as_f64().unwrap_or(1.0) as f32
                    } else {
                        1.0
                    };
                    ui.image((
                        texture.id(),
                        egui::vec2(w as f32, h as f32) * factor * press,
                    ));
                });
            }
        });
    }

    fn candidate(&self, kind: Kind) -> Value {
        let mut value = self.value.clone();
        if kind == Kind::Button && value.get("press_scale").is_some() {
            value["state"]["on push"] = value["state"]["idle"].clone();
        }
        value
    }

    fn button_fields(&mut self, ui: &mut egui::Ui, root: &std::path::Path) {
        let mut repeat = self.value.get("repeat_width").is_some();
        let previous_repeat = repeat;
        ui.vertical(|ui| {
            ui.label("画像構成");
            egui::ComboBox::from_id_salt("button-image-layout")
                .width(ui.available_width().max(1.0))
                .truncate()
                .selected_text(if repeat {
                    "可変長（端＋中央の反復）"
                } else {
                    "1枚の画像・UV"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut repeat, false, "1枚の画像・UV");
                    ui.selectable_value(&mut repeat, true, "可変長（端＋中央の反復）");
                });
        });
        if repeat != previous_repeat {
            if repeat {
                self.value["repeat_width"] = json!(240);
                for state in ["idle", "on push"] {
                    let part = image_part(&self.value["state"][state]);
                    self.value["state"][state]["repeat"] = part;
                }
            } else {
                self.value
                    .as_object_mut()
                    .unwrap()
                    .shift_remove("repeat_width");
                for state in ["idle", "on push"] {
                    if let Some(fields) = self.value["state"][state].as_object_mut() {
                        fields.shift_remove("repeat");
                        fields.shift_remove("edge_layout");
                    }
                }
            }
        }
        if repeat {
            let mut width = self.value["repeat_width"].as_u64().unwrap_or(240);
            ui.horizontal(|ui| {
                ui.label("完成幅（px）");
                if crate::widgets::numeric_input::drag(ui, &mut width, |field| {
                    field.range(1..=8192)
                })
                .changed()
                {
                    self.value["repeat_width"] = json!(width);
                }
            });
        }
        let mut scaled = self.value.get("press_scale").is_some();
        let previous_scaled = scaled;
        ui.vertical(|ui| {
            ui.label("押下時の見た目");
            egui::ComboBox::from_id_salt("button-press-appearance")
                .width(ui.available_width().max(1.0))
                .truncate()
                .selected_text(if scaled {
                    "通常画像を縮小する"
                } else {
                    "別の画像に切り替える"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut scaled, false, "別の画像に切り替える");
                    ui.selectable_value(&mut scaled, true, "通常画像を縮小する");
                });
        });
        if scaled != previous_scaled {
            if scaled {
                self.value["press_scale"] = json!(0.9);
            } else {
                self.value
                    .as_object_mut()
                    .unwrap()
                    .shift_remove("press_scale");
            }
        }
        if scaled {
            let mut percent = self.value["press_scale"].as_f64().unwrap_or(0.9) * 100.0;
            ui.horizontal(|ui| {
                ui.label("押下倍率（%）");
                if crate::widgets::numeric_input::drag(ui, &mut percent, |field| {
                    field.range(2.0..=100.0)
                })
                .changed()
                {
                    // Authored press multiplier = percentage / 100.
                    self.value["press_scale"] = json!(percent / 100.0);
                }
            });
        } else if ui.button("通常の画像一式を押下中にコピー").clicked() {
            self.value["state"]["on push"] = self.value["state"]["idle"].clone();
        }
        if repeat {
            for state in if scaled {
                &["idle"][..]
            } else {
                &["idle", "on push"][..]
            } {
                self.edge_fields(ui, root, state);
            }
        }
    }

    fn edge_fields(&mut self, ui: &mut egui::Ui, root: &std::path::Path, state: &str) {
        let item = &mut self.value["state"][state];
        let previous = item["edge_layout"]["mode"]
            .as_str()
            .unwrap_or("left")
            .to_owned();
        let mut mode = previous.to_owned();
        ui.push_id(state, |ui| {
            egui::ComboBox::from_id_salt("edge-layout")
                .width(ui.available_width().max(1.0))
                .truncate()
                .selected_text(format!(
                    "{}：{}",
                    if state == "idle" {
                        "押下前"
                    } else {
                        "押下中"
                    },
                    match mode.as_str() {
                        "right" => "右端のみ",
                        "separate" => "左右別指定",
                        "both" => "左右一体画像",
                        _ => "左端のみ",
                    }
                ))
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        ("left", "左端のみ"),
                        ("right", "右端のみ"),
                        ("separate", "左右別指定"),
                        ("both", "左右一体画像"),
                    ] {
                        if value != "both" || self.legacy_both {
                            ui.selectable_value(&mut mode, value.to_owned(), label);
                        }
                    }
                });
            if mode != previous {
                match mode.as_str() {
                    "left" => {
                        item.as_object_mut().unwrap().shift_remove("edge_layout");
                    }
                    "right" => item["edge_layout"] = json!({"mode":"right"}),
                    "separate" => {
                        item["edge_layout"] = json!({"mode":"separate","right":image_part(item)})
                    }
                    _ => item["edge_layout"] = json!({"mode":"both","left":1,"right":1}),
                }
            }
            if mode == "both" {
                ui.horizontal(|ui| {
                    for (key, label) in [("left", "左幅"), ("right", "右幅")] {
                        let mut width = item["edge_layout"][key].as_u64().unwrap_or(1);
                        if crate::widgets::numeric_input::drag(ui, &mut width, |field| {
                            field.prefix(format!("{label} ")).range(1..=8192)
                        })
                        .changed()
                        {
                            item["edge_layout"][key] = json!(width);
                        }
                    }
                });
                if ui.button("左右に均等分割").clicked() {
                    let width = scene_logic::document::image_source(item, PathUse::Runtime, false)
                        .ok()
                        .and_then(|source| scene::image(root, source).ok())
                        .and_then(|(pixels, uv)| {
                            uv.pixels(TextureSize::new(pixels.size[0], pixels.size[1])?)
                        })
                        .map(|rect| rect.size()[0]);
                    if let Some(width) = width.filter(|width| *width >= 2) {
                        // Left half receives floor(width / 2), right receives the remainder.
                        item["edge_layout"]["left"] = json!(width / 2);
                        item["edge_layout"]["right"] = json!(width - width / 2);
                    }
                }
            }
        });
    }

    fn select_slot(&mut self, ui: &mut egui::Ui) {
        let mut slots = Vec::new();
        material_picker::source_slots(&self.value, "", &mut slots);
        if self.value.get("press_scale").is_some() {
            slots.retain(|slot| !slot.starts_with("/state/on push"));
        }
        if !slots.contains(&self.slot) {
            self.slot = slots.first().cloned().unwrap_or_default();
        }
        if slots.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label("編集対象");
                for slot in slots {
                    let mut label = uv_editor::slot_label(&slot);
                    if (slot.ends_with("/idle") || slot.ends_with("/on push"))
                        && let Some(state) = self.value.pointer(&slot)
                        && state.get("repeat").is_some()
                    {
                        label.push_str(match state["edge_layout"]["mode"].as_str() {
                            Some("separate") => "・左端",
                            Some("right") => "・右端",
                            Some("both") => "・左右一体",
                            _ => "・端",
                        });
                    }
                    ui.selectable_value(&mut self.slot, slot, label);
                }
            });
        }
    }

    fn show_cycle_uv_copy(&mut self, ui: &mut egui::Ui, valid: bool) {
        let selected = self.cycle_index();
        let Some(states) = self.value["states"].as_array_mut() else {
            return;
        };
        let Some(source) = states.get(selected).map(|state| &state["image"]) else {
            return;
        };
        let targets = states
            .iter()
            .enumerate()
            .filter(|(index, state)| *index != selected && state["image"]["file"].is_string())
            .count();
        let enabled =
            valid && source["file"].is_string() && source["uv"].is_object() && targets > 0;
        if ui
            .add_enabled(enabled, egui::Button::new("現在のUV範囲を他の状態へコピー"))
            .on_hover_text(format!("他の画像ファイル指定の状態（{targets}件）に適用します。plistのフレームは変更しません。"))
            .on_disabled_hover_text("コピー元と他の状態に画像ファイルを指定してください。plistのフレームは対象外です。")
            .clicked()
        {
            let uv = source["uv"].clone();
            for (index, state) in states.iter_mut().enumerate() {
                if index != selected && state["image"]["file"].is_string() {
                    state["image"]["uv"] = uv.clone();
                }
            }
        }
    }

    fn copy_uv(&mut self) {
        let counterpart = [
            ("/state/idle", "/state/on push"),
            ("/state/on push", "/state/idle"),
            ("/state/off", "/state/on"),
            ("/state/on", "/state/off"),
        ]
        .into_iter()
        .find_map(|(from, to)| {
            self.slot
                .strip_prefix(from)
                .map(|suffix| format!("{to}{suffix}"))
        });
        let uv = self
            .value
            .pointer(&self.slot)
            .and_then(|source| source.get("uv"))
            .cloned();
        if let Some(path) = counterpart
            && let Some(uv) = uv
            && let Some(target) = self.value.pointer_mut(&path)
            && target.get("file").is_some()
        {
            target["uv"] = uv;
        }
    }

    fn update_preview(&mut self, ctx: &egui::Context, root: &std::path::Path, kind: Kind) {
        let mut candidate = self.candidate(kind);
        if kind == Kind::Cycle
            && let Some(states) = candidate["states"].as_array_mut()
            && self.cycle_index() < states.len()
        {
            states.swap(0, self.cycle_index());
        }
        if kind == Kind::Toggle {
            candidate["default"] = json!("off");
        }
        if self.rendered.as_ref() == Some(&candidate) {
            return;
        }
        self.rendered = Some(candidate.clone());
        let result = (|| {
            let primary =
                scene::resolve_visual(root, kind, &candidate, 0)?.ok_or("Missing image")?;
            let primary = primary.preview_pixels()?;
            let alternate = if candidate.get("press_scale").is_some() && kind == Kind::Button {
                Some(primary.clone())
            } else {
                scene::alternate_visual(root, kind, &candidate, 0)?
                    .map(|image| image.preview_pixels())
                    .transpose()?
            };
            Ok::<_, String>(
                std::iter::once(primary)
                    .chain(alternate)
                    .collect::<Vec<_>>(),
            )
        })();
        match result {
            Ok(images) => {
                self.previews = images
                    .iter()
                    .map(|pixels| {
                        ctx.load_texture(
                            "source-preview",
                            egui::ColorImage::from_rgba_unmultiplied(
                                pixels.size.map(|n| n as usize),
                                &pixels.rgba,
                            ),
                            egui::TextureOptions::LINEAR,
                        )
                    })
                    .collect();
                self.error.clear();
            }
            Err(error) => {
                self.previews.clear();
                self.error = error;
            }
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variable_button_preview_and_scaled_press_share_the_normal_state() {
        let root = std::env::temp_dir().join(format!("tools-source-editor-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/ui")).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
            &[255u8; 64][..],
        )
        .unwrap();
        std::fs::write(root.join("assets/ui/test.png"), png).unwrap();
        let source = json!({"file":"./assets/ui/test.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        let mut draft = Draft {
            reference: AssetRef::parse("ui.button.test").unwrap(),
            value: json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0,"repeat_width":16,"press_scale":0.9,"state":{"idle":{"file":source["file"],"uv":source["uv"],"repeat":source},"on push":source}}),
            slot: "/state/idle".into(),
            legacy_both: false,
            rendered: None,
            previews: Vec::new(),
            error: String::new(),
        };
        let candidate = draft.candidate(Kind::Button);
        assert_eq!(candidate["state"]["idle"], candidate["state"]["on push"]);
        draft.update_preview(&egui::Context::default(), &root, Kind::Button);
        assert!(draft.error.is_empty(), "{}", draft.error);
        assert_eq!(draft.previews.len(), 2);
        assert_eq!(draft.previews[0].size(), [16, 4]);
        assert_eq!(draft.previews[1].size(), [16, 4]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
