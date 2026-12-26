use crate::scene_view::{AssetRef, SceneDocument, Value, egui, kind_label, scene};
use scene_logic::document::DocumentEditError;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct ScrollPanel {
    draft: Option<Draft>,
    search: String,
    members_only: bool,
    reset_scroll: bool,
}

struct Draft {
    original: Option<(String, Value)>,
    name: String,
    settings: Value,
}

impl Draft {
    fn existing(name: &str, settings: &Value) -> Self {
        Self {
            original: Some((name.to_owned(), settings.clone())),
            name: name.to_owned(),
            settings: settings.clone(),
        }
    }

    fn dirty(&self) -> bool {
        self.original
            .as_ref()
            .is_none_or(|(name, settings)| *name != self.name || *settings != self.settings)
    }

    fn conflict(&self, scene: &SceneDocument) -> bool {
        self.original
            .as_ref()
            .is_some_and(|(name, settings)| scene.scroll_groups.get(name) != Some(settings))
    }
}

impl ScrollPanel {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneDocument,
        value: &Value,
        selected: &BTreeSet<AssetRef>,
        status: &mut String,
    ) -> Option<Value> {
        self.sync(scene);
        self.select(ui, scene);
        let draft = self.draft.as_mut()?;
        if draft.conflict(scene) {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "シーン側でグループが変更されました。最新の設定を読み込んでください。",
            );
            if ui.button("最新の設定を読み込む").clicked() {
                self.draft = draft.original.as_ref().and_then(|(name, _)| {
                    scene
                        .scroll_groups
                        .get(name)
                        .map(|settings| Draft::existing(name, settings))
                });
            }
            return None;
        }
        edit_settings(ui, draft);
        edit_members(
            ui,
            scene,
            selected,
            draft,
            &mut self.search,
            &mut self.members_only,
            &mut self.reset_scroll,
        );
        self.actions(ui, scene, value, status)
    }

    fn sync(&mut self, scene: &SceneDocument) {
        if let Some(draft) = &self.draft
            && !draft.dirty()
            && draft.conflict(scene)
        {
            self.draft = draft.original.as_ref().and_then(|(name, _)| {
                scene
                    .scroll_groups
                    .get(name)
                    .map(|settings| Draft::existing(name, settings))
            });
        }
        if self.draft.is_none() {
            self.draft = scene
                .scroll_groups
                .first_key_value()
                .map(|(name, settings)| Draft::existing(name, settings));
        }
    }

    fn select(&mut self, ui: &mut egui::Ui, scene: &SceneDocument) {
        let dirty = self.draft.as_ref().is_some_and(Draft::dirty);
        let current = self
            .draft
            .as_ref()
            .and_then(|draft| draft.original.as_ref())
            .map(|(name, _)| name.as_str());
        let mut choice = None;
        let mut create = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("グループ");
            ui.add_enabled_ui(!dirty, |ui| {
                egui::ComboBox::from_id_salt("scroll-group-selection")
                    .selected_text(current.unwrap_or(if dirty {
                        "新規（未反映）"
                    } else {
                        "未登録"
                    }))
                    .show_ui(ui, |ui| {
                        for (name, settings) in &scene.scroll_groups {
                            let count = settings["members"].as_array().map_or(0, Vec::len);
                            if ui
                                .selectable_label(
                                    current == Some(name),
                                    format!("{name}（{count}件）"),
                                )
                                .clicked()
                            {
                                choice = Some(Draft::existing(name, settings));
                            }
                        }
                    });
                create = ui.button("新規グループ").clicked();
            });
            if dirty {
                ui.label("未反映の変更あり");
            }
        });
        if create {
            let name = (1..)
                .map(|index| format!("scroll_{index}"))
                .find(|name| !scene.scroll_groups.contains_key(name))
                .expect("unused scroll group name");
            choice = Some(Draft {
                original: None,
                name,
                settings: json!({"px":0,"py":0,"width":640,"height":360,"scroll_x":false,"scroll_y":true,"members":[]}),
            });
        }
        if let Some(choice) = choice {
            self.draft = Some(choice);
            self.search.clear();
            self.members_only = false;
            self.reset_scroll = true;
        }
    }

    fn actions(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        let draft = self.draft.as_ref()?;
        let original = draft.original.as_ref().map(|(name, _)| name.as_str());
        let mut result = None;
        let mut replacement = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(draft.dirty(), egui::Button::new("シーンに反映"))
                .clicked()
            {
                let edit = scene.set_scroll_group(original, &draft.name, draft.settings.clone());
                match finish_edit(value, edit) {
                    Ok(next) => {
                        replacement = Some(Some(Draft::existing(&draft.name, &draft.settings)));
                        result = Some(next);
                        *status = "スクロールグループを反映しました。".into();
                    }
                    Err(error) => *status = error,
                }
            } else if ui
                .add_enabled(draft.dirty(), egui::Button::new("変更を戻す"))
                .clicked()
            {
                replacement = Some(
                    draft
                        .original
                        .as_ref()
                        .map(|(name, settings)| Draft::existing(name, settings)),
                );
                status.clear();
            } else if ui
                .add_enabled(
                    original.is_some() && !draft.dirty(),
                    egui::Button::new("グループを削除"),
                )
                .clicked()
                && let Some(name) = original
                && rfd::MessageDialog::new()
                    .set_title("スクロールグループを削除")
                    .set_description(format!(
                        "「{name}」と、このグループを対象にするイベントを削除します。"
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                match finish_edit(value, scene.remove_scroll_group(name)) {
                    Ok(next) => {
                        replacement = Some(None);
                        result = Some(next);
                        *status = "スクロールグループを削除しました。".into();
                    }
                    Err(error) => *status = error,
                }
            }
        });
        if let Some(replacement) = replacement {
            self.draft = replacement;
        }
        result
    }
}

fn finish_edit(
    value: &Value,
    edit: Result<SceneDocument, DocumentEditError>,
) -> Result<Value, String> {
    let next = edit.map_err(|error| match error {
        DocumentEditError::InvalidName => {
            "グループ名を入力してください。制御文字は使用できません。".into()
        }
        DocumentEditError::Group(details) => format!(
            "グループの名前・表示範囲・所属、または参照イベントを確認してください。詳細: {details}"
        ),
        other => format!("スクロールグループを更新できませんでした。詳細: {other:?}"),
    })?;
    scene::edited_value(value, next)
}

fn edit_settings(ui: &mut egui::Ui, draft: &mut Draft) {
    ui.horizontal(|ui| {
        ui.label("グループ名");
        ui.add(
            egui::TextEdit::singleline(&mut draft.name)
                .desired_width(260.0)
                .char_limit(128),
        );
    });
    ui.strong("表示範囲");
    egui::Grid::new("scroll-group-geometry").show(ui, |ui| {
        for fields in [
            [("px", "中心 X"), ("py", "中心 Y")],
            [("width", "幅"), ("height", "高さ")],
        ] {
            for (key, label) in fields {
                ui.label(label);
                let mut number = draft.settings[key].as_f64().unwrap_or_default();
                if crate::widgets::numeric_input::drag(ui, &mut number, |field| field.suffix(" px"))
                    .changed()
                {
                    draft.settings[key] = json!(number);
                }
            }
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        for (key, label) in [("scroll_x", "横スクロール"), ("scroll_y", "縦スクロール")]
        {
            let mut enabled = draft.settings[key].as_bool().unwrap_or(false);
            if ui.checkbox(&mut enabled, label).changed() {
                draft.settings[key] = json!(enabled);
            }
        }
    });
}

fn edit_members(
    ui: &mut egui::Ui,
    scene: &SceneDocument,
    selected: &BTreeSet<AssetRef>,
    draft: &mut Draft,
    search: &mut String,
    members_only: &mut bool,
    reset_scroll: &mut bool,
) {
    let Ok(layout) = scene.layout() else {
        ui.label("レイヤーを取得できません。");
        return;
    };
    let Some(members) = draft.settings["members"].as_array_mut() else {
        ui.label("所属アセットの設定が不正です。");
        return;
    };
    let original = draft.original.as_ref().map(|(name, _)| name.as_str());
    let occupied: BTreeMap<_, _> = scene
        .scroll_groups
        .iter()
        .filter(|(name, _)| Some(name.as_str()) != original)
        .flat_map(|(name, settings)| {
            settings["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |member| Some((member.as_str()?, name.as_str())))
        })
        .collect();
    let mut included: BTreeSet<String> = members
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    ui.separator();
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("所属アセット {}件", included.len()));
        let has_selected = selected.iter().any(|asset| {
            !occupied.contains_key(asset.as_str())
                && !included.contains(asset.as_str())
                && layout.layers.contains(asset)
        });
        if ui
            .add_enabled(has_selected, egui::Button::new("選択中のレイヤーを追加"))
            .clicked()
        {
            for asset in selected {
                if !occupied.contains_key(asset.as_str()) && layout.layers.contains(asset) {
                    changed |= included.insert(asset.as_str().to_owned());
                }
            }
        }
    });
    let search_box = crate::list_ui::search(
        ui,
        "scroll-group-members-search",
        search,
        "アセット名・種類を検索",
        false,
        false,
    );
    let filter_changed = ui.checkbox(members_only, "所属アセットのみ").changed();
    let query = crate::list_ui::SearchQuery::new(search);
    let entries: Vec<_> = layout
        .layers
        .iter()
        .rev()
        .filter(|reference| {
            (!*members_only || included.contains(reference.as_str()))
                && (query.matches(reference.as_str())
                    || query.matches(&format!(
                        "{} {}",
                        kind_label(reference.parts().0),
                        reference.parts().1
                    )))
        })
        .collect();
    if entries.is_empty() {
        ui.label("表示するアセットがありません。");
    }
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("scroll-group-members")
        .max_height(240.0);
    if std::mem::take(reset_scroll) || search_box.changed || filter_changed {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    scroll.show_rows(
        ui,
        ui.spacing().interact_size.y,
        entries.len(),
        |ui, range| {
            for reference in &entries[range] {
                let key = reference.as_str();
                changed |= member_row(ui, reference, occupied.get(key).copied(), &mut included);
            }
        },
    );
    if changed {
        members.retain(|member| member.as_str().is_some_and(|name| included.remove(name)));
        members.extend(
            layout
                .layers
                .iter()
                .filter(|reference| included.contains(reference.as_str()))
                .map(|reference| json!(reference.as_str())),
        );
    }
}

fn member_row(
    ui: &mut egui::Ui,
    reference: &AssetRef,
    other: Option<&str>,
    included: &mut BTreeSet<String>,
) -> bool {
    let key = reference.as_str();
    let checked = included.contains(key);
    let (kind, name) = reference.parts();
    let state = other.unwrap_or(if checked { "所属" } else { "未所属" });
    let label = format!("{state}　{} · {name}", kind_label(kind));
    let description = other.map_or_else(
        || key.to_owned(),
        |group| format!("{key} は「{group}」に所属しています。"),
    );
    let clicked = ui
        .add_enabled(
            other.is_none(),
            egui::Button::new(label)
                .selected(checked)
                .wrap_mode(egui::TextWrapMode::Truncate),
        )
        .on_disabled_hover_text(&description)
        .on_hover_text(description)
        .clicked();
    if clicked && !included.insert(key.to_owned()) {
        included.remove(key);
    }
    clicked
}
