#[path = "../../../rust/authoring/editor_creation.rs"]
mod editor_creation;
use super::*;
use scene_logic::{
    asset::{AssetPath, ImageSource, PathUse},
    edit::Kind,
};
use serde_json::json;

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Normal,
    Uv,
    Isometric,
    Exclusive,
}

pub(super) const KINDS: [(&str, Kind); 8] = [
    ("Image", Kind::Image),
    ("Button", Kind::Button),
    ("Toggle", Kind::Toggle),
    ("Window", Kind::Window),
    ("Animation", Kind::Animation),
    ("Background", Kind::Background),
    ("BGM", Kind::Bgm),
    ("SE", Kind::Se),
];

impl SceneEditor {
    pub(super) fn insert_panel(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        let mut result = None;
        egui::CollapsingHeader::new("素材と種類")
            .default_open(true)
            .show(ui, |ui| {
                let previous_kind = self.create_kind;
                egui::ComboBox::from_id_salt("new-kind")
                    .selected_text(KINDS[self.create_kind].0)
                    .show_ui(ui, |ui| {
                        for (index, (label, _)) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut self.create_kind, index, *label);
                        }
                    });
                if let Some(position) = self.create_position {
                    let [x, y] = self.camera.spawn_position(position);
                    ui.label(format!("配置位置：X {x} / Y {y}"));
                }
                let kind = KINDS[self.create_kind].1;
                if previous_kind != self.create_kind {
                    self.create_mode = Mode::Normal;
                    self.create_path.clear();
                    self.create_key.clear();
                    self.create_sprite.clear();
                    self.create_name.clear();
                }
                if self.create_mode == Mode::Exclusive {
                    self.exclusive_fields(ui, scene);
                } else if self.create_name.is_empty() && kind != Kind::Background {
                    self.create_name = new_name(scene, kind, KINDS[self.create_kind].0);
                }
                if kind != Kind::Background && self.create_mode != Mode::Exclusive {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut self.create_name);
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button("素材を選択").clicked() {
                        self.create_picker
                            .begin(doc.root(), kind, &self.create_path);
                    }
                    ui.label(&self.create_path);
                });
                if let Some(choice) = self.create_picker.show(ui, doc.root()) {
                    self.create_path = choice.path;
                    self.create_key = choice.variant.clone();
                    self.create_sprite = choice.variant;
                }
                if kind == Kind::Animation {
                    ui.label("Motion key");
                    ui.label(&self.create_key);
                } else if self.create_path.to_ascii_lowercase().ends_with(".plist") {
                    ui.label("Sprite name");
                    ui.label(&self.create_sprite);
                }
                if ui
                    .add_enabled(!self.create_path.is_empty(), egui::Button::new("Register"))
                    .clicked()
                {
                    match self.register(doc, scene, value, kind) {
                        Ok(next) => {
                            result = Some(next);
                            self.create_name.clear();
                            status.clear();
                        }
                        Err(error) => *status = error,
                    }
                }
            });
        result
    }

    fn exclusive_fields(&mut self, ui: &mut egui::Ui, scene: &SceneDocument) {
        if self.create_group.is_empty() {
            self.create_group = (1..)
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
            self.create_name = "switch".into();
            self.create_count = 2;
            self.create_initial = 1;
        }
        egui::Grid::new("exclusive-placement-fields").show(ui, |ui| {
            ui.label("グループ名");
            ui.text_edit_singleline(&mut self.create_group);
            ui.end_row();
            ui.label("要素名の接頭辞");
            ui.text_edit_singleline(&mut self.create_name);
            ui.end_row();
            ui.label("個数");
            ui.add(egui::DragValue::new(&mut self.create_count).range(2..=12));
            ui.end_row();
            self.create_initial = self.create_initial.clamp(1, self.create_count);
            ui.label("初期ON番号");
            ui.add(egui::DragValue::new(&mut self.create_initial).range(1..=self.create_count));
            ui.end_row();
        });
    }

    fn register(
        &mut self,
        doc: &Document,
        scene: &SceneDocument,
        value: &Value,
        kind: Kind,
    ) -> Result<Value, String> {
        let path =
            AssetPath::new(&self.create_path, PathUse::Runtime).map_err(|e| format!("{e:?}"))?;
        let name = if kind == Kind::Background {
            "main"
        } else {
            &self.create_name
        };
        let reference = AssetRef::new(kind, name).ok_or("Invalid asset name")?;
        let position = self.create_position.unwrap_or([0.0; 2]);
        let [x, y] = if self.create_mode == Mode::Exclusive {
            position
        } else {
            self.camera.spawn_position(position)
        };
        let mut record = json!({"px":x,"py":y,"sx":1,"sy":1,"rotate":0});
        let source = if path.is_one_of(&["plist"]) {
            json!({"source":{"type":"plist_sprite","plist":self.create_path,"sprite":self.create_sprite}})
        } else {
            json!({"file":self.create_path,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}})
        };
        if self.create_mode == Mode::Exclusive {
            let source_ref = scene_logic::document::image_source(&source, PathUse::Runtime, true)
                .map_err(|error| format!("{error:?}"))?;
            scene::image(doc.root(), source_ref)?;
            let (next, _, selected) = editor_creation::insert_exclusive(
                scene,
                editor_creation::ExclusivePlacement {
                    group: &self.create_group,
                    prefix: &self.create_name,
                    count: self.create_count,
                    initial: self.create_initial,
                    position: [x, y],
                    source: &source,
                },
            )?;
            self.layers.selected = AssetRef::new(Kind::Toggle, &selected);
            self.layers.selected_roots = self.layers.selected.iter().cloned().collect();
            return scene::edited_value(value, next);
        }
        match kind {
            Kind::Button => record["state"] = json!({"idle":source,"on push":source}),
            Kind::Toggle => {
                record["state"] = json!({"off":source,"on":source});
                record["default"] = json!("off");
            }
            Kind::Animation => {
                record["file"] = json!(self.create_path);
                record["key"] = json!(self.create_key);
                crate::animation_view::Animation::load(doc.root(), &record)?;
            }
            Kind::Window => {
                record["file"] = json!(self.create_path);
                window_defaults(doc.root(), path, &mut record)?;
            }
            Kind::Image => {
                record
                    .as_object_mut()
                    .unwrap()
                    .extend(source.as_object().unwrap().clone());
            }
            Kind::Background => {
                record = scene
                    .assets
                    .background
                    .get("main")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                record["file"] = json!(self.create_path);
            }
            Kind::Bgm | Kind::Se => {
                if !path.is_one_of(&["hca"]) {
                    return Err("Scene audio requires HCA".into());
                }
                record = json!({"file":self.create_path});
            }
        }
        if kind != Kind::Animation {
            scene::resolve_visual(doc.root(), kind, &record, 0)?;
        }
        if self.create_mode == Mode::Isometric {
            scene_logic::document::IsometricBinding::initialize([x, y])
                .and_then(|binding| binding.write(&mut record))
                .map_err(|error| format!("{error:?}"))?;
        }
        let next = if kind == Kind::Background && scene.assets.background.contains_key("main") {
            let mut next = scene.clone();
            next.assets.background.insert("main".into(), record.clone());
            next
        } else {
            scene
                .insert_root(
                    &reference,
                    record.clone(),
                    scene_logic::layout::LoadingFlags::default(),
                )
                .map_err(|e| format!("{e:?}"))?
        };
        if self.create_mode == Mode::Uv && !path.is_one_of(&["plist"]) {
            self.uv_editor.request_first(&record, kind == Kind::Image);
        }
        self.layers.selected = Some(reference.clone());
        self.layers.selected_roots = if matches!(kind, Kind::Background | Kind::Bgm | Kind::Se) {
            Default::default()
        } else {
            std::collections::BTreeSet::from([reference])
        };
        scene::edited_value(value, next)
    }
}

fn new_name(scene: &SceneDocument, kind: Kind, label: &str) -> String {
    let base = format!("new_{}", label.to_lowercase());
    let Ok(layout) = scene.layout() else {
        return base;
    };
    (1..10_000)
        .map(|index| {
            if index == 1 {
                base.clone()
            } else {
                format!("{base}_{index}")
            }
        })
        .find(|name| {
            AssetRef::new(kind, name)
                .is_some_and(|reference| !layout.nodes.contains_key(&reference))
        })
        .unwrap_or_default()
}

fn window_defaults(
    root: &std::path::Path,
    path: AssetPath<'_>,
    record: &mut Value,
) -> Result<(), String> {
    let (pixels, _) = scene::image(root, ImageSource::File { path, uv: None })?;
    let [width, height] = pixels.size;
    if width < 3 || height < 3 {
        return Err("9スライスには幅・高さが各3px以上の画像が必要です。".into());
    }
    // New window placement uses 1.5 times the source dimensions and
    // one-fifth borders, as in the existing editor.
    let [w, h] = [width, height].map(|extent| {
        (f64::from(extent) * 1.5)
            .round_ties_even()
            .min(f64::from(scene_logic::window::MAX_BASE_SIDE)) as u32
    });
    let [left, top] = [width, height].map(|extent| (extent / 5).max(1));
    record["size"] = json!({"width":w,"height":h});
    record["slice"] = json!({"left":left,"right":left,"top":top,"bottom":top});
    record["slice_mode"] = json!("nine");
    record["fill"] = json!("repeat");
    record["alpha"] = json!("source");
    Ok(())
}
