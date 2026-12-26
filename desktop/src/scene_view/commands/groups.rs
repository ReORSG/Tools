mod scroll;

#[path = "../../../../rust/preview/authoring/toggle_choices.rs"]
mod toggle_choices;

use crate::scene_view::{AssetRef, BTreeMap, SceneDocument, Value, egui, scene};
use scene_logic::edit::Kind;
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::scene_view) struct GroupPanel {
    scroll: scroll::ScrollPanel,
    toggle_tab: bool,
    toggle_group: String,
    toggle_members: std::collections::BTreeSet<String>,
    initial: String,
}

impl GroupPanel {
    pub(in crate::scene_view) fn select_scroll(&mut self) {
        self.toggle_tab = false;
    }

    pub(in crate::scene_view) fn select_toggles(
        &mut self,
        scene: &SceneDocument,
        selected: &std::collections::BTreeSet<AssetRef>,
    ) {
        self.toggle_tab = true;
        self.toggle_members = selected
            .iter()
            .filter(|reference| reference.parts().0 == Kind::Toggle)
            .map(|reference| reference.parts().1.to_owned())
            .collect();
        let group = self
            .toggle_members
            .iter()
            .next()
            .and_then(|name| scene.assets.ui.toggle[name]["group"].as_str());
        if let Some(group) = group.filter(|group| {
            self.toggle_members
                .iter()
                .all(|name| scene.assets.ui.toggle[name]["group"] == *group)
        }) {
            self.toggle_group = group.to_owned();
            self.toggle_members.extend(
                scene
                    .assets
                    .ui
                    .toggle
                    .iter()
                    .filter(|(_, record)| record["group"] == group)
                    .map(|(name, _)| name.clone()),
            );
        } else {
            self.toggle_group = (1..)
                .map(|index| format!("switch_{index}"))
                .find(|group| {
                    !scene
                        .assets
                        .ui
                        .toggle
                        .values()
                        .any(|record| record["group"] == *group)
                })
                .unwrap();
        }
        self.initial = self
            .toggle_members
            .iter()
            .find(|name| scene.assets.ui.toggle[*name]["default"] == "on")
            .or_else(|| self.toggle_members.first())
            .cloned()
            .unwrap_or_default();
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneDocument,
        value: &Value,
        selected: &BTreeSet<AssetRef>,
        status: &mut String,
    ) -> Option<Value> {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.toggle_tab, false, "スクロールグループ");
            ui.selectable_value(&mut self.toggle_tab, true, "排他トグル");
        });
        ui.separator();
        if !self.toggle_tab {
            return self.scroll.show(ui, scene, value, selected, status);
        }
        self.show_toggles(ui, scene, value, status)
    }

    fn show_toggles(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        let mut result = None;
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label("グループ名");
                ui.text_edit_singleline(&mut self.toggle_group);
            });
            self.toggle_members
                .retain(|name| scene.assets.ui.toggle.contains_key(name));
            for name in scene.assets.ui.toggle.keys() {
                let mut selected = self.toggle_members.contains(name);
                if ui.checkbox(&mut selected, name).changed() {
                    if selected {
                        self.toggle_members.insert(name.clone());
                    } else {
                        self.toggle_members.remove(name);
                    }
                }
            }
            ui.label("開始時にオンにするトグル");
            egui::ComboBox::from_id_salt("initial-toggle")
                .selected_text(&self.initial)
                .show_ui(ui, |ui| {
                    for name in &self.toggle_members {
                        ui.selectable_value(&mut self.initial, name.clone(), name);
                    }
                });
            ui.horizontal(|ui| {
                for (label, grouping) in [
                    (
                        "排他グループを反映",
                        scene_logic::document::ToggleGrouping::Exclusive {
                            group: &self.toggle_group,
                            initial: &self.initial,
                        },
                    ),
                    (
                        "グループから外す",
                        scene_logic::document::ToggleGrouping::Independent,
                    ),
                ] {
                    if ui.button(label).clicked() {
                        let members = self.toggle_members.iter().map(String::as_str).collect();
                        let selected = self
                            .toggle_members
                            .iter()
                            .filter_map(|name| AssetRef::new(Kind::Toggle, name))
                            .collect();
                        let choices = initial_choices(value, &selected);
                        match scene
                            .configure_toggle_group(&members, grouping, &choices)
                            .map_err(|e| format!("{e:?}"))
                            .and_then(|next| scene::edited_value(value, next))
                        {
                            Ok(next) => {
                                result = Some(next);
                                status.clear();
                            }
                            Err(error) => *status = error,
                        }
                    }
                }
            });
        });
        result
    }
}

// The authoring tool repairs groups using the first surviving registration
// when the previous initial toggle was removed.
pub(in crate::scene_view) fn initial_choices(
    value: &Value,
    selected: &std::collections::BTreeSet<AssetRef>,
) -> BTreeMap<String, String> {
    let Some(toggles) = value["assets"]["ui"]["toggle button"].as_object() else {
        return BTreeMap::new();
    };
    toggle_choices::initial_choices(toggles.iter().filter_map(|(name, record)| {
        let group = record["group"].as_str()?;
        let reference = AssetRef::new(Kind::Toggle, name)?;
        (!selected.contains(&reference)).then_some((name.as_str(), group))
    }))
}

pub(in crate::scene_view) fn layer_controls(
    ui: &mut egui::Ui,
    scene: &SceneDocument,
    value: &Value,
    reference: &AssetRef,
) -> Option<Result<Value, String>> {
    if matches!(reference.parts().0, Kind::Bgm | Kind::Se | Kind::Background)
        || !scene
            .asset_order
            .iter()
            .any(|name| name == reference.as_str())
    {
        return None;
    }
    layer_list_controls(ui, scene, value, Some(reference))
}

pub(in crate::scene_view) fn layer_list_controls(
    ui: &mut egui::Ui,
    scene: &SceneDocument,
    value: &Value,
    reference: Option<&AssetRef>,
) -> Option<Result<Value, String>> {
    let index = scene
        .asset_order
        .iter()
        .position(|name| reference.is_some_and(|reference| name == reference.as_str()));
    let mut target = None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                index.is_some_and(|index| index > 0),
                egui::Button::new("背面へ"),
            )
            .clicked()
        {
            target = index.and_then(|index| index.checked_sub(1));
        }
        if ui
            .add_enabled(
                index.is_some_and(|index| index + 1 < scene.asset_order.len()),
                egui::Button::new("前面へ"),
            )
            .clicked()
        {
            target = index.map(|index| index + 1);
        }
        if ui
            .add_enabled(
                index.is_some_and(|index| index > 0),
                egui::Button::new("最背面"),
            )
            .clicked()
        {
            target = Some(0);
        }
        if ui
            .add_enabled(
                index.is_some_and(|index| index + 1 < scene.asset_order.len()),
                egui::Button::new("最前面"),
            )
            .clicked()
        {
            target = Some(scene.asset_order.len() - 1);
        }
    });
    let target = AssetRef::parse(scene.asset_order.get(target?)?)?;
    Some(reorder_layer(scene, value, reference?, &target))
}

pub(in crate::scene_view) fn reorder_layer(
    scene: &SceneDocument,
    value: &Value,
    from: &AssetRef,
    to: &AssetRef,
) -> Result<Value, String> {
    let mut next = scene.clone();
    let from = next
        .asset_order
        .iter()
        .position(|name| name == from.as_str())
        .ok_or("Missing source layer")?;
    let to = next
        .asset_order
        .iter()
        .position(|name| name == to.as_str())
        .ok_or("Missing target layer")?;
    let moved = next.asset_order.remove(from);
    next.asset_order.insert(to, moved);
    next.layout().map_err(|error| format!("{error:?}"))?;
    scene::edited_value(value, next)
}
