use crate::scene_view::{
    AssetRef, BTreeMap, SceneDocument, Value, egui, properties::material_picker, scene,
};
use scene_logic::edit::Kind;
use serde_json::json;

#[derive(Default)]
pub(in crate::scene_view) struct EventEditor {
    open_requested: bool,
    draft: Option<Draft>,
    picker: material_picker::MaterialPicker,
}
struct Draft {
    owner: AssetRef,
    events: Vec<Value>,
    effect: String,
    event_type: String,
    target: String,
    scene_browser: crate::widgets::scene_browser::SceneBrowser,
    target_filter: String,
    source: Option<material_picker::Choice>,
    error: String,
}
const BUTTON_EVENTS: &[(&str, &str)] = &[
    ("show_scroll_group", "グループ表示"),
    ("hide_scroll_group", "グループ非表示"),
    ("toggle_scroll_group", "グループ表示切替"),
    ("open_overlay", "オーバーレイを開く"),
    ("close_overlay", "オーバーレイを閉じる"),
];
const TOGGLE_EVENTS: &[(&str, &str)] = &[
    ("hide", "アセット非表示"),
    ("show_existing", "既存アセットを表示"),
    ("show", "新規素材を表示"),
    ("show_scroll_group", "グループ表示"),
];

impl EventEditor {
    pub(in crate::scene_view) fn request_open(&mut self) {
        self.open_requested = true;
    }
    pub(in crate::scene_view) fn active(&self) -> bool {
        self.draft.is_some()
    }
    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        scene: &SceneDocument,
        value: &Value,
        reference: &AssetRef,
        status: &mut String,
    ) -> Option<Value> {
        let layout = scene.layout().ok()?;
        let node = layout.nodes.get(reference)?;
        let kind = reference.parts().0;
        if !matches!(kind, Kind::Button | Kind::Toggle)
            || (kind == Kind::Toggle && node.owner.is_some())
        {
            return None;
        }
        ui.separator();
        ui.strong("動作・イベント");
        if std::mem::take(&mut self.open_requested)
            || ui
                .button(format!(
                    "動作を編集（{}件）",
                    node.data["events"].as_array().map_or(0, Vec::len)
                ))
                .clicked()
        {
            self.draft = Some(Draft {
                owner: reference.clone(),
                events: node.data["events"].as_array().cloned().unwrap_or_default(),
                effect: node.data["se"].as_str().unwrap_or_default().into(),
                event_type: if kind == Kind::Button {
                    "show_scroll_group".into()
                } else {
                    "show_existing".into()
                },
                target: String::new(),
                scene_browser: Default::default(),
                target_filter: String::new(),
                source: None,
                error: String::new(),
            });
        }
        let draft = self.draft.as_mut()?;
        if draft.owner != *reference {
            self.draft = None;
            self.picker.close();
            return None;
        }
        let roots = layout
            .nodes
            .iter()
            .filter(|(reference, node)| {
                node.owner.is_none()
                    && matches!(
                        reference.parts().0,
                        Kind::Image
                            | Kind::Button
                            | Kind::Toggle
                            | Kind::Cycle
                            | Kind::Window
                            | Kind::Animation
                    )
            })
            .map(|(reference, _)| reference.as_str().to_owned())
            .collect::<Vec<_>>();
        let response = egui::Modal::new(egui::Id::new("scene-event-editor")).show(ui.ctx(), |ui| {
            ui.heading(format!("動作・イベント: {}", reference.parts().1));
            let effects = std::iter::once(crate::list_ui::Item {
                key: "",
                label: "SEなし",
                tooltip: "SEなし",
            })
            .chain(scene.assets.se.keys().map(|name| crate::list_ui::Item {
                key: name,
                label: name,
                tooltip: name,
            }))
            .collect::<Vec<_>>();
            let width = 260.0_f32.min(ui.available_width());
            if let Some(effect) = crate::widgets::choice_picker::choose(
                ui,
                "event-se",
                if draft.effect.is_empty() {
                    "SEなし"
                } else {
                    &draft.effect
                },
                Some(&draft.effect),
                &effects,
                width,
            ) {
                draft.effect = effect;
            }
            draft.list(ui);
            draft.add(ui, root, &roots, scene, &layout.layers, &mut self.picker);
            if !draft.error.is_empty() {
                ui.label(&draft.error);
            }
            ui.horizontal(|ui| {
                (
                    ui.button("適用").clicked(),
                    ui.button("キャンセル").clicked(),
                )
            })
            .inner
        });
        if response.inner.0 {
            match draft.apply(scene, value) {
                Ok(next) => {
                    self.draft = None;
                    self.picker.close();
                    status.clear();
                    return Some(next);
                }
                Err(error) => draft.error = error,
            }
        }
        if response.inner.1 || response.should_close() {
            self.draft = None;
            self.picker.close();
        }
        None
    }
}

impl Draft {
    fn list(&mut self, ui: &mut egui::Ui) {
        let count = self.events.len();
        let mut remove = None;
        let mut swap = None;
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for (index, event) in self.events.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let event_type = event["type"].as_str().unwrap_or_default();
                        let label = BUTTON_EVENTS
                            .iter()
                            .chain(TOGGLE_EVENTS)
                            .find(|(kind, _)| *kind == event_type)
                            .map_or(event_type, |(_, label)| *label);
                        ui.label(format!(
                            "{}  {}",
                            label,
                            event["target"]
                                .as_str()
                                .or_else(|| event["group"].as_str())
                                .or_else(|| event["scene"].as_str())
                                .or_else(|| event["asset"]["name"].as_str())
                                .unwrap_or_default()
                        ));
                        if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                            swap = Some((index, index - 1));
                        }
                        if ui
                            .add_enabled(index + 1 < count, egui::Button::new("↓"))
                            .clicked()
                        {
                            swap = Some((index, index + 1));
                        }
                        if ui.button("削除").clicked() {
                            remove = Some(index);
                        }
                    });
                }
            });
        if let Some(index) = remove {
            self.events.remove(index);
        } else if let Some((a, b)) = swap {
            self.events.swap(a, b);
        }
    }

    fn add(
        &mut self,
        ui: &mut egui::Ui,
        root: &std::path::Path,
        roots: &[String],
        scene: &SceneDocument,
        layers: &[AssetRef],
        picker: &mut material_picker::MaterialPicker,
    ) {
        let choices = if self.owner.parts().0 == Kind::Button {
            BUTTON_EVENTS
        } else {
            TOGGLE_EVENTS
        };
        egui::ComboBox::from_id_salt("event-type")
            .selected_text(
                choices
                    .iter()
                    .find(|(key, _)| *key == self.event_type)
                    .map_or("イベント種類", |(_, label)| *label),
            )
            .show_ui(ui, |ui| {
                for (key, label) in choices {
                    if ui
                        .selectable_value(&mut self.event_type, (*key).into(), *label)
                        .changed()
                    {
                        self.target.clear();
                        self.target_filter.clear();
                        self.source = None;
                    }
                }
            });
        if self.event_type == "show" {
            if ui.button("表示する画像・plistを選択").clicked() {
                picker.begin(root, Kind::Image, "");
            }
            if let Some(choice) = picker.show(ui, root) {
                self.source = Some(choice);
            }
            if let Some(choice) = &self.source {
                crate::list_ui::path_label(ui, &choice.path);
            }
            if ui
                .add_enabled(self.source.is_some(), egui::Button::new("イベント追加"))
                .clicked()
                && let Some(choice) = self.source.take()
            {
                let names = self
                    .events
                    .iter()
                    .filter_map(|event| event["asset"]["name"].as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                let name = (self.events.len() + 1..)
                    .map(|number| format!("popup_{number}"))
                    .find(|name| {
                        !names.contains(name.as_str())
                            && !layers
                                .iter()
                                .any(|reference| reference.parts() == (Kind::Image, name.as_str()))
                    })
                    .unwrap();
                let mut data = if choice.path.to_ascii_lowercase().ends_with(".plist") {
                    json!({"source":{"type":"plist_sprite","plist":choice.path,"sprite":choice.variant}})
                } else {
                    json!({"file":choice.path,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}})
                };
                for (key, value) in [("px", 0), ("py", 0), ("sx", 1), ("sy", 1), ("rotate", 0)] {
                    data[key] = json!(value);
                }
                self.events.push(json!({"type":"show","asset":{"group":"image","name":name,"layer":layers.len(),"data":data,"critical":false,"prefetch":false}}));
            }
        } else if self.event_type == "close_overlay" {
            if ui.button("イベント追加").clicked() {
                self.events.push(json!({"type":"close_overlay"}));
            }
        } else {
            let group_event = self.event_type.ends_with("scroll_group");
            let overlay_event = self.event_type == "open_overlay";
            let groups = scene.scroll_groups.keys().cloned().collect::<Vec<_>>();
            let candidates = if group_event {
                &groups
            } else if overlay_event {
                &scene.overlays
            } else {
                roots
            };
            egui::ComboBox::from_id_salt("event-target")
                .width(ui.available_width().max(1.0))
                .truncate()
                .height(480.0)
                .close_behavior(egui::popup::PopupCloseBehavior::CloseOnClickOutside)
                .selected_text(if self.target.is_empty() {
                    "対象を選択"
                } else {
                    &self.target
                })
                .show_ui(ui, |ui| {
                    if overlay_event {
                        if let Some(name) = self.scene_browser.show(
                            ui,
                            candidates.iter().map(String::as_str),
                            &self.target,
                        ) {
                            self.target = name;
                            ui.memory_mut(|memory| memory.close_popup());
                        }
                        return;
                    }
                    crate::list_ui::search(
                        ui,
                        "event-target-search",
                        &mut self.target_filter,
                        "対象を検索",
                        false,
                        false,
                    );
                    let query = crate::list_ui::SearchQuery::new(&self.target_filter);
                    let filtered: Vec<_> = candidates
                        .iter()
                        .filter(|target| {
                            target.as_str() != self.owner.as_str() && query.matches(target)
                        })
                        .collect();
                    egui::ScrollArea::vertical().max_height(240.0).show_rows(
                        ui,
                        ui.spacing().interact_size.y,
                        filtered.len(),
                        |ui, range| {
                            for target in &filtered[range] {
                                if crate::list_ui::navigation_row(
                                    ui,
                                    target,
                                    self.target == **target,
                                    target,
                                )
                                .clicked()
                                {
                                    self.target = (*target).clone();
                                    ui.memory_mut(|memory| memory.close_popup());
                                }
                            }
                        },
                    );
                });
            if ui
                .add_enabled(
                    candidates.contains(&self.target) && !self.target.is_empty(),
                    egui::Button::new("イベント追加"),
                )
                .clicked()
            {
                let event = if group_event {
                    json!({"type":self.event_type,"group":self.target})
                } else if overlay_event {
                    json!({"type":"open_overlay","scene":self.target})
                } else {
                    json!({"type":self.event_type,"target":self.target})
                };
                self.events.push(event);
            }
        }
    }

    fn apply(&self, scene: &SceneDocument, value: &Value) -> Result<Value, String> {
        let layout = scene.layout().map_err(|e| format!("{e:?}"))?;
        let original = layout
            .nodes
            .get(&self.owner)
            .ok_or("イベントの設定先が見つかりません。")?
            .data;
        let previous = original["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(embedded_reference)
            .collect::<std::collections::BTreeSet<_>>();
        let retained = self
            .events
            .iter()
            .filter_map(embedded_reference)
            .collect::<std::collections::BTreeSet<_>>();
        let removed = previous
            .difference(&retained)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let mut next = if removed.is_empty() {
            value.clone()
        } else {
            scene::edited_value(
                value,
                scene
                    .delete_assets(&removed, &BTreeMap::new())
                    .map_err(|e| format!("{e:?}"))?,
            )?
        };
        let base = SceneDocument::from_resolved_value(next.clone(), None)?;
        let base_layout = base.layout().map_err(|e| format!("{e:?}"))?;
        let mut order = base_layout.layers.clone();
        order.extend(
            self.events
                .iter()
                .filter_map(embedded_reference)
                .filter(|reference| !previous.contains(reference)),
        );
        let mut events = self.events.clone();
        for event in &mut events {
            if let Some(reference) = embedded_reference(event) {
                event["asset"]["layer"] = json!(
                    order
                        .iter()
                        .position(|layer| *layer == reference)
                        .ok_or("イベントで追加する要素のレイヤーが見つかりません。")?
                );
            }
        }
        let owner = scene::record(&mut next, &self.owner, &base_layout)
            .ok_or("イベントの設定先が見つかりません。")?;
        let fields = owner
            .as_object_mut()
            .ok_or("イベントの設定先の形式が不正です。")?;
        if events.is_empty() {
            fields.shift_remove("events");
        } else {
            fields.insert("events".into(), json!(events));
        }
        if self.effect.is_empty() {
            fields.shift_remove("se");
        } else {
            fields.insert("se".into(), json!(self.effect));
        }
        SceneDocument::from_resolved_value(next.clone(), None)?
            .prepare(scene::LIMITS)
            .map_err(|e| format!("{e:?}"))?;
        Ok(next)
    }
}
fn embedded_reference(event: &Value) -> Option<AssetRef> {
    if event["type"] != "show" {
        return None;
    }
    let group = event["asset"]["group"].as_str()?;
    AssetRef::parse(&format!("ui.{group}.{}", event["asset"]["name"].as_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_event_edits_keep_layer_order_and_remove_the_child() {
        let image = json!({"file":"./assets/a.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        let value = json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{"first":{"file":"./assets/a.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0}},"button":{},"toggle button":{"owner":{"px":0,"py":0,"sx":1,"sy":1,"rotate":0,"default":"off","state":{"off":image,"on":image}}},"window":{}}},"asset_order":["ui.image.first","ui.toggle button.owner"],"critical":[],"prefetch":[]});
        let scene = SceneDocument::from_resolved_value(value.clone(), None).unwrap();
        let mut draft = Draft {
            owner: AssetRef::parse("ui.toggle button.owner").unwrap(),
            events: vec![
                json!({"type":"show","asset":{"group":"image","name":"popup_1","layer":0,"data":{"file":"./assets/a.png","px":0,"py":0,"sx":1,"sy":1,"rotate":0},"critical":false,"prefetch":false}}),
            ],
            effect: String::new(),
            event_type: String::new(),
            target: String::new(),
            scene_browser: Default::default(),
            target_filter: String::new(),
            source: None,
            error: String::new(),
        };
        let next = draft.apply(&scene, &value).unwrap();
        let inserted = SceneDocument::from_resolved_value(next.clone(), None).unwrap();
        assert_eq!(
            inserted.layout().unwrap().layers.last().unwrap().as_str(),
            "ui.image.popup_1"
        );
        draft.events.clear();
        let removed = draft.apply(&inserted, &next).unwrap();
        let removed = SceneDocument::from_resolved_value(removed, None).unwrap();
        assert_eq!(
            removed.layout().unwrap().layers,
            scene.layout().unwrap().layers
        );
    }
}
