#[path = "../../../../rust/preview/authoring/toggle_choices.rs"]
mod toggle_choices;

use crate::scene_view::{AssetRef, BTreeMap, SceneDocument, Value, egui, scene};
use scene_logic::edit::Kind;
use serde_json::json;

#[derive(Default)]
pub(in crate::scene_view) struct GroupPanel {
    selection: Option<String>,
    new_name: String,
    settings: Value,
    toggle_group: String,
    toggle_members: std::collections::BTreeSet<String>,
    initial: String,
}

impl GroupPanel {
    pub(in crate::scene_view) fn select_toggles(
        &mut self,
        scene: &SceneDocument,
        selected: &std::collections::BTreeSet<AssetRef>,
    ) {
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
        status: &mut String,
    ) -> Option<Value> {
        let mut result = None;
        egui::CollapsingHeader::new("スクロールグループ").default_open(true).show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{if ui.button("New group").clicked(){self.selection=None;self.new_name="scroll_1".into();self.settings=json!({"px":0,"py":0,"width":640,"height":360,"scroll_x":false,"scroll_y":true,"members":[]});}for (name,settings) in &scene.scroll_groups{if ui.selectable_label(self.selection.as_ref()==Some(name),name).clicked(){self.selection=Some(name.clone());self.new_name=name.clone();self.settings=settings.clone();}}});
            if !self.settings.is_object(){return;}
            ui.text_edit_singleline(&mut self.new_name);
            egui::Grid::new("group-geometry").show(ui,|ui|{for row in [[("px","X "),("py","Y ")],[("width","幅 "),("height","高さ ")]] {for (key,label) in row {let mut number=self.settings[key].as_f64().unwrap_or_default();if crate::widgets::numeric_input::drag(ui, &mut number, |field| field.prefix(label)).changed(){self.settings[key]=json!(number);}}ui.end_row();}for (key,label) in [("scroll_x","横スクロール"),("scroll_y","縦スクロール")]{let mut flag=self.settings[key].as_bool().unwrap_or(false);if ui.checkbox(&mut flag,label).changed(){self.settings[key]=json!(flag);}}ui.end_row();});
            if let Ok(layout)=scene.layout(){let Some(members)=self.settings["members"].as_array_mut() else{*status="Invalid scroll group members".into();return;};for reference in &layout.layers{let mut member=members.iter().any(|name|name==reference.as_str());if ui.checkbox(&mut member,reference.as_str()).changed(){if member{members.push(json!(reference.as_str()));}else{members.retain(|name|name!=reference.as_str());}}}}
            if ui.button("Apply scroll group").clicked(){let next=scene.set_scroll_group(self.selection.as_deref(),&self.new_name,self.settings.clone()).map_err(|e|format!("{e:?}")).and_then(|next|scene::edited_value(value,next));match next{Ok(next)=>{result=Some(next);self.selection=Some(self.new_name.clone());status.clear();},Err(error)=>*status=error}}
            if ui.add_enabled(self.selection.is_some(),egui::Button::new("Remove scroll group")).clicked()&&let Some(name)=&self.selection{match scene.remove_scroll_group(name).map_err(|e|format!("{e:?}")).and_then(|next|scene::edited_value(value,next)){Ok(next)=>{result=Some(next);self.selection=None;self.settings=Value::Null;},Err(error)=>*status=error}}
        });
        egui::CollapsingHeader::new("排他トグル設定")
            .default_open(true)
            .show(ui, |ui| {
                ui.text_edit_singleline(&mut self.toggle_group);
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
                            "Apply exclusive group",
                            scene_logic::document::ToggleGrouping::Exclusive {
                                group: &self.toggle_group,
                                initial: &self.initial,
                            },
                        ),
                        (
                            "Make independent",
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
