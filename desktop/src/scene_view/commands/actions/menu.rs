use super::*;
impl Actions<'_, '_> {
    fn open_creation(&mut self, index: usize, mode: creation::Mode) {
        self.editor.create_shape = None;
        self.editor.create_kind = index;
        self.editor.create_mode = mode;
        self.editor.create_group.clear();
        self.editor.create_path.clear();
        self.editor.create_name.clear();
        self.editor.create_key.clear();
        self.editor.create_sprite.clear();
        self.editor.add_open = true;
    }

    fn add_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("素材を追加", |ui| {
            use creation::Mode;
            for (label, index, mode) in [
                ("画像を配置", 0, Mode::Normal),
                ("画像をUVで配置", 0, Mode::Uv),
                ("画像を等角投影で配置", 0, Mode::Isometric),
                ("ボタンを配置", 1, Mode::Normal),
                ("ボタンをUVで配置", 1, Mode::Uv),
                ("トグルを配置", 2, Mode::Normal),
                ("トグルをUVで配置", 2, Mode::Uv),
                ("スライス画像を配置", 3, Mode::Normal),
                ("commonFrame12を配置", 3, Mode::CommonFrame12),
                ("アニメーションを配置", 4, Mode::Normal),
                ("排他トグルを配置（個数指定）", 2, Mode::Exclusive),
                ("BGMを登録", 6, Mode::Normal),
                ("SEを登録", 7, Mode::Normal),
                ("循環ボタンを配置", 8, Mode::Normal),
            ] {
                if ui.button(label).clicked() {
                    self.open_creation(index, mode);
                    ui.close_menu();
                }
            }
        });
        ui.menu_button("図形を追加", |ui| {
            for (label, mode) in [
                ("矩形", creation::Mode::Rectangle),
                ("楕円", creation::Mode::Ellipse),
            ] {
                if ui.button(label).clicked() {
                    self.open_creation(0, mode);
                    ui.close_menu();
                }
            }
        });
        if ui.button("スクロール範囲を設定").clicked() {
            self.editor.groups_open = true;
            self.editor.group_panel.select_scroll();
            ui.close_menu();
        }
        ui.menu_button("背景", |ui| {
            if ui.button("背景を設定").clicked() {
                self.editor.create_kind = 5;
                self.editor.create_mode = creation::Mode::Normal;
                self.editor.create_path.clear();
                self.editor.create_name.clear();
                self.editor.create_key.clear();
                self.editor.create_sprite.clear();
                self.editor.add_open = true;
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    self.scene.assets.background.contains_key("main"),
                    egui::Button::new("背景全体ボタン"),
                )
                .clicked()
            {
                self.editor.background_editor.request_open();
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    self.scene.assets.background.contains_key("main"),
                    egui::Button::new("背景を削除"),
                )
                .clicked()
                && let Some(background) = AssetRef::new(Kind::Background, "main")
            {
                self.delete(Some(&BTreeSet::from([background])));
                ui.close_menu();
            }
        });
    }
    pub(in crate::scene_view) fn context_menu(
        &mut self,
        layer_menu: Option<&egui::Response>,
        view: Viewport,
        document: &Document,
    ) {
        if self.response.secondary_clicked()
            && let Some(point) = self.response.interact_pointer_pos()
        {
            let local = point - self.response.rect.min;
            // Scene origin is at the viewport center with an upward Y axis.
            self.editor.create_position = Some([
                (f64::from(local.x) - view.center[0]) / view.scale,
                (view.center[1] - f64::from(local.y)) / view.scale,
            ]);
        }

        let menu_response = layer_menu.unwrap_or(self.response);
        menu_response.context_menu(|ui| {
            if layer_menu.is_none() {
                self.add_menu(ui);
            }
            if ui
                .add_enabled(
                    self.editor.clipboard.is_some(),
                    egui::Button::new("貼り付け"),
                )
                .clicked()
                && self.paste()
            {
                ui.close_menu();
            }
            let selection = if self.editor.layers.selected_roots.is_empty() {
                self.editor
                    .layers
                    .selected
                    .iter()
                    .filter(|reference| self.prepared.layout.layers.contains(reference))
                    .cloned()
                    .collect()
            } else {
                self.editor.layers.selected_roots.clone()
            };
            if selection.is_empty() {
                return;
            }
            ui.label(format!("{}件選択中", selection.len()));

            self.selection_menu(ui, &selection);
            if selection.len() == 1 && self.single_menu(ui, document) {
                return;
            }
            if ui
                .add_enabled(
                    !self.editor.layers.selected_roots.is_empty(),
                    egui::Button::new("複製"),
                )
                .clicked()
            {
                self.duplicate();
                ui.close_menu();
            }
            if ui.button("削除").clicked() {
                self.delete(Some(&selection));
                ui.close_menu();
            }
        });
    }
    fn selection_menu(&mut self, ui: &mut egui::Ui, selection: &BTreeSet<AssetRef>) {
        if !self.editor.layers.selected_roots.is_empty()
            && selection
                .iter()
                .all(|reference| reference.parts().0 == Kind::Toggle)
            && ui.button("排他トグル設定").clicked()
        {
            self.editor
                .group_panel
                .select_toggles(self.scene, selection);
            self.editor.groups_open = true;
            ui.close_menu();
        }
        ui.menu_button("情報をコピー", |ui| {
            if ui.button("名前").clicked() {
                ui.ctx().copy_text(
                    selection
                        .iter()
                        .map(|reference| reference.parts().1)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                ui.close_menu();
            }
            if ui.button("参照名").clicked() {
                ui.ctx().copy_text(
                    selection
                        .iter()
                        .map(AssetRef::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                ui.close_menu();
            }
            if selection.len() == 1
                && let Some(reference) = &self.editor.layers.selected
                && let Some(node) = self.prepared.layout.nodes.get(reference)
            {
                Self::material_info(ui, node.data);
                let mut slots = Vec::new();
                material_picker::source_slots(node.data, "", &mut slots);
                let uv: serde_json::Map<String, Value> = slots
                    .into_iter()
                    .filter_map(|slot| {
                        let value = node.data.pointer(&slot)?.get("uv")?.clone();
                        Some((if slot.is_empty() { "uv".into() } else { slot }, value))
                    })
                    .collect();
                if ui
                    .add_enabled(!uv.is_empty(), egui::Button::new("UV情報"))
                    .clicked()
                {
                    let value = if uv.len() == 1 {
                        uv.into_iter()
                            .next()
                            .map(|(_, value)| value)
                            .unwrap_or_default()
                    } else {
                        Value::Object(uv)
                    };
                    ui.ctx().copy_text(value.to_string());
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui
            .add_enabled(
                !self.editor.layers.selected_roots.is_empty(),
                egui::Button::new("コピー"),
            )
            .clicked()
        {
            self.copy(ui);
            ui.close_menu();
        }
        if selection.len() == 1
            && let Some(reference) = &self.editor.layers.selected
            && !self.editor.layers.locked.contains(reference)
            && ui.button("名前を変更").clicked()
        {
            self.editor.layers.rename = reference.parts().1.to_owned();
            self.editor.layers.rename_open = true;
            ui.close_menu();
        }
    }
    fn single_menu(&mut self, ui: &mut egui::Ui, document: &Document) -> bool {
        if let Some(reference) = self.editor.layers.selected.clone()
            && let Some(node) = self.prepared.layout.nodes.get(&reference)
        {
            let reference = &reference;
            let kind = reference.parts().0;

            if self.editor.layers.locked.contains(reference) {
                ui.label("ロック中（レイヤー一覧で解除）");
                return false;
            }
            if effect_editor::supported(kind) && ui.button("SEを設定").clicked() {
                self.editor.effect_editor =
                    Some(effect_editor::EffectEditor::new(reference, node.data));
                ui.close_menu();
                return true;
            }
            let layout_changed = ui
                .menu_button("レイヤー・配置", |ui| {
                    let shown = self.visible.contains(reference.as_str());
                    if ui
                        .button(if shown {
                            "編集画面で非表示"
                        } else {
                            "編集画面で表示"
                        })
                        .clicked()
                    {
                        self.editor
                            .layers
                            .editor_visibility
                            .insert(reference.as_str().to_owned(), !shown);
                        ui.close_menu();
                    }
                    if let Some(next) =
                        groups::layer_controls(ui, self.scene, &self.draft.value, reference)
                    {
                        match next {
                            Ok(next) => {
                                self.draft.value = std::borrow::Cow::Owned(next);
                                self.draft.changed = true;
                            }
                            Err(error) => *self.status = error,
                        }
                        ui.close_menu();
                        return true;
                    }
                    false
                })
                .inner
                .unwrap_or(false);
            if layout_changed {
                return true;
            }
            if !matches!(kind, Kind::Background | Kind::Bgm | Kind::Se) {
                let is_shape = node.data["source"]["type"] == "shape";
                let converted = ui
                    .menu_button("素材・見た目", |ui| {
                        if !is_shape
                            && matches!(
                                kind,
                                Kind::Image
                                    | Kind::Button
                                    | Kind::Toggle
                                    | Kind::Cycle
                                    | Kind::Window
                            )
                            && ui
                                .button(if kind == Kind::Cycle {
                                    "循環ボタンの状態を編集"
                                } else {
                                    "素材・UVを編集"
                                })
                                .clicked()
                        {
                            self.editor.source_editor.request_open();
                            ui.close_menu();
                        }
                        if !is_shape
                            && let Some((next, selected)) = conversion::show(
                                ui,
                                document.root(),
                                self.scene,
                                reference,
                                &self.draft.value,
                                self.status,
                            )
                        {
                            self.draft.value = std::borrow::Cow::Owned(next);
                            self.editor.layers.selected_roots =
                                std::collections::BTreeSet::from([selected.clone()]);
                            self.editor.layers.selected = Some(selected);
                            self.draft.changed = true;
                            ui.close_menu();
                            return true;
                        }
                        if !matches!(kind, Kind::Background | Kind::Bgm | Kind::Se) {
                            for (label, key) in [("左右反転", "flip_x"), ("上下反転", "flip_y")]
                            {
                                if ui.button(label).clicked()
                                    && let Some(record) = scene::record(
                                        self.draft.value.to_mut(),
                                        reference,
                                        &self.prepared.layout,
                                    )
                                {
                                    record[key] =
                                        serde_json::json!(!record[key].as_bool().unwrap_or(false));
                                    self.draft.changed = true;
                                    ui.close_menu();
                                }
                            }
                        }
                        if !matches!(kind, Kind::Background | Kind::Bgm | Kind::Se)
                            && ui.button("テキストを編集").clicked()
                        {
                            self.editor.text_editor.request_open();
                            ui.close_menu();
                        }
                        if !is_shape && matches!(kind, Kind::Image | Kind::Button | Kind::Toggle) {
                            ui.menu_button("UV編集", |ui| {
                                self.editor.uv_editor.request_menu(
                                    ui,
                                    node.data,
                                    kind == Kind::Image,
                                )
                            });
                        }
                        if kind == Kind::Window
                            && ui.button("スライス画像の分割線・完成プレビュー").clicked()
                        {
                            self.editor.window_editor.request_open();
                            ui.close_menu();
                        }
                        false
                    })
                    .inner
                    .unwrap_or(false);
                if converted {
                    return true;
                }
            }
            if kind == Kind::Button || (kind == Kind::Toggle && node.owner.is_none()) {
                ui.menu_button("動作・遷移", |ui| {
                    if kind == Kind::Button && ui.button("シーン遷移を編集").clicked() {
                        self.editor.transition_editor.request_open();
                        ui.close_menu();
                    }
                    if matches!(kind, Kind::Button | Kind::Toggle)
                        && node.owner.is_none()
                        && ui.button("動作・イベントを編集").clicked()
                    {
                        self.editor.event_editor.request_open();
                        ui.close_menu();
                    }
                });
            }
        }

        false
    }
    fn material_info(ui: &mut egui::Ui, data: &Value) {
        let mut slots = Vec::new();
        material_picker::source_slots(data, "", &mut slots);
        if ui
            .add_enabled(!slots.is_empty(), egui::Button::new("素材情報"))
            .clicked()
        {
            let mut details = Vec::new();
            for slot in &slots {
                if let Some(source) = data.pointer(slot) {
                    for (label, field) in [
                        ("パス", &source["file"]),
                        ("plist", &source["source"]["plist"]),
                        ("スプライトキー", &source["source"]["sprite"]),
                        ("モーションキー", &source["key"]),
                    ] {
                        if let Some(text) = field.as_str() {
                            details.push(format!("{slot} {label}: {text}"));
                        }
                    }
                }
            }
            for (index, label) in data["texts"].as_array().into_iter().flatten().enumerate() {
                if let Some(font) = label["font"].as_str() {
                    details.push(format!("テキスト {} フォント: {font}", index + 1));
                }
            }
            ui.ctx().copy_text(details.join("\n"));
            ui.close_menu();
        }
    }
}
