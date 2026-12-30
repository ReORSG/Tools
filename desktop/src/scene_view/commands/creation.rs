#[path = "../../../../rust/authoring/editor_creation.rs"]
mod editor_creation;
use crate::scene_view::{AssetRef, Document, SceneDocument, SceneEditor, Value, egui, scene};
use scene_logic::{
    asset::{AssetPath, ImageSource, PathUse},
    edit::Kind,
};
use serde_json::json;

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub(in crate::scene_view) enum Mode {
    #[default]
    Normal,
    Uv,
    Isometric,
    Exclusive,
    CommonFrame12,
    Rectangle,
    Ellipse,
}

pub(in crate::scene_view) const KINDS: [(&str, Kind); 9] = [
    ("Image", Kind::Image),
    ("Button", Kind::Button),
    ("Toggle", Kind::Toggle),
    ("Window", Kind::Window),
    ("Animation", Kind::Animation),
    ("Background", Kind::Background),
    ("BGM", Kind::Bgm),
    ("SE", Kind::Se),
    ("Cycle", Kind::Cycle),
];

const KIND_LABELS: [&str; 9] = [
    "画像",
    "ボタン",
    "トグルボタン",
    "ウィンドウ",
    "アニメーション",
    "背景",
    "BGM",
    "SE",
    "循環ボタン",
];

impl SceneEditor {
    pub(in crate::scene_view) fn insert_panel(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        let mut result = None;
        if matches!(self.editing.create_mode, Mode::Rectangle | Mode::Ellipse) {
            return self.shape_insert_panel(ui, scene, value, status);
        }
        egui::CollapsingHeader::new("素材と種類")
            .default_open(true)
            .show(ui, |ui| {
                let previous_kind = self.editing.create_kind;
                egui::ComboBox::from_id_salt("new-kind")
                    .selected_text(KIND_LABELS[self.editing.create_kind])
                    .show_ui(ui, |ui| {
                        for (index, label) in KIND_LABELS.iter().enumerate() {
                            ui.selectable_value(&mut self.editing.create_kind, index, *label);
                        }
                    });
                if let Some(position) = self.editing.create_position {
                    let [x, y] = self.gestures.camera.spawn_position(position);
                    ui.label(format!("配置位置：X {x} / Y {y}"));
                }
                let kind = KINDS[self.editing.create_kind].1;
                if previous_kind != self.editing.create_kind {
                    self.editing.create_mode = Mode::Normal;
                    self.editing.create_path.clear();
                    self.editing.create_key.clear();
                    self.editing.create_sprite.clear();
                    self.editing.create_name.clear();
                }
                if self.editing.create_mode == Mode::Exclusive {
                    self.exclusive_fields(ui, scene);
                } else if self.editing.create_name.is_empty() && kind != Kind::Background {
                    self.editing.create_name =
                        new_name(scene, kind, KINDS[self.editing.create_kind].0);
                }
                if kind != Kind::Background && self.editing.create_mode != Mode::Exclusive {
                    ui.horizontal(|ui| {
                        ui.label("名前");
                        ui.text_edit_singleline(&mut self.editing.create_name);
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button("素材を選択").clicked() {
                        self.editing.create_picker.begin(
                            doc.root(),
                            kind,
                            &self.editing.create_path,
                        );
                    }
                    if self.editing.create_path.is_empty() {
                        ui.weak("未選択");
                    } else {
                        crate::list_ui::path_label(ui, &self.editing.create_path);
                    }
                });
                if let Some(choice) = self.editing.create_picker.show(ui, doc.root()) {
                    self.editing.create_path = choice.path;
                    self.editing.create_key = choice.variant.clone();
                    self.editing.create_sprite = choice.variant;
                }
                if kind == Kind::Window {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("プリセット");
                        ui.selectable_value(&mut self.editing.create_mode, Mode::Normal, "標準");
                        ui.selectable_value(
                            &mut self.editing.create_mode,
                            Mode::CommonFrame12,
                            "commonFrame12",
                        );
                    });
                    if self.editing.create_mode == Mode::CommonFrame12 {
                        ui.weak("commonframe_bi12.png を選択してください。");
                    }
                }
                if kind == Kind::Animation {
                    ui.label("モーション");
                    crate::list_ui::path_label(ui, &self.editing.create_key);
                } else if self
                    .editing
                    .create_path
                    .to_ascii_lowercase()
                    .ends_with(".plist")
                {
                    ui.label("スプライト名");
                    crate::list_ui::path_label(ui, &self.editing.create_sprite);
                }
                if ui
                    .add_enabled(
                        !self.editing.create_path.is_empty(),
                        egui::Button::new("登録"),
                    )
                    .clicked()
                {
                    match self.register(doc, scene, value, kind) {
                        Ok(next) => {
                            result = Some(next);
                            self.editing.create_name.clear();
                            status.clear();
                        }
                        Err(error) => *status = error,
                    }
                }
            });
        result
    }

    fn exclusive_fields(&mut self, ui: &mut egui::Ui, scene: &SceneDocument) {
        if self.editing.create_group.is_empty() {
            self.editing.create_group = (1..)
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
            self.editing.create_name = "switch".into();
            self.editing.create_count = 2;
            self.editing.create_initial = 1;
        }
        egui::Grid::new("exclusive-placement-fields").show(ui, |ui| {
            ui.label("グループ名");
            ui.text_edit_singleline(&mut self.editing.create_group);
            ui.end_row();
            ui.label("要素名の接頭辞");
            ui.text_edit_singleline(&mut self.editing.create_name);
            ui.end_row();
            ui.label("個数");
            crate::widgets::numeric_input::drag(ui, &mut self.editing.create_count, |field| {
                field.range(2..=12)
            });
            ui.end_row();
            self.editing.create_initial = self
                .editing
                .create_initial
                .clamp(1, self.editing.create_count);
            ui.label("初期ON番号");
            crate::widgets::numeric_input::drag(ui, &mut self.editing.create_initial, |field| {
                field.range(1..=self.editing.create_count)
            });
            ui.end_row();
        });
    }

    fn shape_insert_panel(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        ui.heading("図形を追加");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.editing.create_mode, Mode::Rectangle, "矩形");
            ui.selectable_value(&mut self.editing.create_mode, Mode::Ellipse, "楕円");
        });
        let geometry = if self.editing.create_mode == Mode::Rectangle {
            "rectangle"
        } else {
            "ellipse"
        };
        if self.editing.create_name.is_empty() {
            self.editing.create_name = new_name(scene, Kind::Image, geometry);
        }
        let name = ui
            .horizontal(|ui| {
                ui.label("名前");
                ui.text_edit_singleline(&mut self.editing.create_name)
            })
            .inner;
        let record = self.editing.create_shape.get_or_insert_with(|| json!({
            "source":{"type":"shape","geometry":geometry,"width":128,"height":64,"fill":{"color":"#FFFFFF"}}
        }));
        record["source"]["geometry"] = json!(geometry);
        if geometry == "ellipse"
            && let Some(source) = record["source"].as_object_mut()
        {
            source.shift_remove("border_radius");
            source.shift_remove("corner_curve");
            source.shift_remove("corner_curve");
        }
        crate::scene_view::properties::details::shape_fields(ui, record, status);
        shape_preview(ui, record);
        let enter = name.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if !ui.button("図形を配置").clicked() && !enter {
            return None;
        }
        let record = record.clone();
        match self.register_shape(scene, value, record) {
            Ok(next) => {
                status.clear();
                self.editing.add_open = false;
                Some(next)
            }
            Err(error) => {
                *status = error;
                None
            }
        }
    }

    fn register_shape(
        &mut self,
        scene: &SceneDocument,
        value: &Value,
        mut record: Value,
    ) -> Result<Value, String> {
        let reference = AssetRef::new(Kind::Image, &self.editing.create_name)
            .ok_or("図形の名前が不正です。")?;
        let [x, y] = self
            .gestures
            .camera
            .spawn_position(self.editing.create_position.unwrap_or([0.0; 2]));
        for (key, number) in [
            ("px", x),
            ("py", y),
            ("sx", 1.0),
            ("sy", 1.0),
            ("rotate", 0.0),
        ] {
            record[key] = json!(number);
        }
        let next = scene
            .insert_root(&reference, record, Default::default())
            .map_err(|error| format!("{error:?}"))?;
        self.editing.layers.selected = Some(reference.clone());
        self.editing.layers.selected_roots = std::collections::BTreeSet::from([reference]);
        scene::edited_value(value, next)
    }

    fn register(
        &mut self,
        doc: &Document,
        scene: &SceneDocument,
        value: &Value,
        kind: Kind,
    ) -> Result<Value, String> {
        let path = AssetPath::new(&self.editing.create_path, PathUse::Runtime)
            .map_err(|e| format!("{e:?}"))?;
        let name = if kind == Kind::Background {
            "main"
        } else {
            &self.editing.create_name
        };
        let reference = AssetRef::new(kind, name).ok_or("アセット名が不正です。")?;
        let position = self.editing.create_position.unwrap_or([0.0; 2]);
        let [x, y] = if self.editing.create_mode == Mode::Exclusive {
            position
        } else {
            self.gestures.camera.spawn_position(position)
        };
        let mut record = json!({"px":x,"py":y,"sx":1,"sy":1,"rotate":0});
        let source = if path.is_one_of(&["plist"]) {
            json!({"source":{"type":"plist_sprite","plist":self.editing.create_path,"sprite":self.editing.create_sprite}})
        } else {
            json!({"file":self.editing.create_path,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}})
        };
        if self.editing.create_mode == Mode::Exclusive {
            let source_ref = scene_logic::document::image_source(&source, PathUse::Runtime, true)
                .map_err(|error| format!("{error:?}"))?;
            scene::image(doc.root(), source_ref)?;
            let (next, _, selected) = editor_creation::insert_exclusive(
                scene,
                editor_creation::ExclusivePlacement {
                    group: &self.editing.create_group,
                    prefix: &self.editing.create_name,
                    count: self.editing.create_count,
                    initial: self.editing.create_initial,
                    position: [x, y],
                    source: &source,
                },
            )?;
            self.editing.layers.selected = AssetRef::new(Kind::Toggle, &selected);
            self.editing.layers.selected_roots =
                self.editing.layers.selected.iter().cloned().collect();
            return scene::edited_value(value, next);
        }
        match kind {
            Kind::Button => record["state"] = json!({"idle":source,"on push":source}),
            Kind::Toggle => {
                record["state"] = json!({"off":source,"on":source});
                record["default"] = json!("off");
            }
            Kind::Cycle => {
                record["states"] =
                    json!([{"name":"state1","image":source},{"name":"state2","image":source}]);
            }
            Kind::Animation => {
                record["file"] = json!(self.editing.create_path);
                record["key"] = json!(self.editing.create_key);
                crate::animation_view::Animation::load(doc.root(), &record)?;
            }
            Kind::Window => {
                record["file"] = json!(self.editing.create_path);
                window_defaults(
                    doc.root(),
                    path,
                    &mut record,
                    self.editing.create_mode == Mode::CommonFrame12,
                )?;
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
                record["file"] = json!(self.editing.create_path);
            }
            Kind::Bgm | Kind::Se => {
                if !path.is_one_of(&["hca", "wav", "mp3", "ogg"]) {
                    return Err("音声にはHCA・WAV・MP3・OGGを指定してください。".into());
                }
                record = json!({"file":self.editing.create_path});
            }
        }
        if kind != Kind::Animation {
            scene::resolve_visual(doc.root(), kind, &record, 0)?;
        }
        if self.editing.create_mode == Mode::Isometric {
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
        if self.editing.create_mode == Mode::Uv && !path.is_one_of(&["plist"]) {
            self.editing
                .uv_editor
                .request_first(&record, kind == Kind::Image);
        }
        self.editing.layers.selected = Some(reference.clone());
        self.editing.layers.selected_roots =
            if matches!(kind, Kind::Background | Kind::Bgm | Kind::Se) {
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
    common_frame: bool,
) -> Result<(), String> {
    let (pixels, _) = scene::image(root, ImageSource::File { path, uv: None })?;
    let [width, height] = pixels.size;
    if common_frame {
        if !scene::is_common_frame12(path.relative()) {
            return Err("commonFrame12にはcommonframe_bi12.pngを選択してください。".into());
        }
        if width < 55 || height < 55 {
            return Err("commonFrame12の元画像は幅・高さともに55px以上が必要です。".into());
        }
        record["size"] = json!({"width":width.min(scene_logic::window::MAX_BASE_SIDE),"height":height.min(scene_logic::window::MAX_BASE_SIDE)});
        record["slice"] = json!({"left":27,"right":27,"top":27,"bottom":27});
        record["slice_mode"] = json!("nine");
        record["fill"] = json!("stretch");
        record["alpha"] = json!("source");
        record["border_radius"] = json!(24);
        record["background_color"] = json!("#4F2B2C");
        return Ok(());
    }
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

#[derive(Clone)]
struct ShapePreview {
    source: Value,
    texture: egui::TextureHandle,
}

fn shape_preview(ui: &mut egui::Ui, record: &Value) {
    let Ok(Some(shape)) = scene_logic::document::Shape::from_image(record) else {
        return;
    };
    let extent = shape.render_size();
    if extent.iter().any(|side| !side.is_finite()) {
        return;
    }
    let id = ui.id().with("new-shape-preview");
    let mut cached = ui.data(|data| data.get_temp::<ShapePreview>(id));
    if cached
        .as_ref()
        .is_none_or(|preview| preview.source != record["source"])
    {
        let Ok(size) = shape.raster_dimensions(128) else {
            return;
        };
        let Ok(rgba) = shape.raster_rgba(size) else {
            return;
        };
        let texture = ui.ctx().load_texture(
            "shape-preview",
            egui::ColorImage::from_rgba_unmultiplied(size.map(|side| side as usize), &rgba),
            egui::TextureOptions::LINEAR,
        );
        let preview = ShapePreview {
            source: record["source"].clone(),
            texture,
        };
        ui.data_mut(|data| data.insert_temp(id, preview.clone()));
        cached = Some(preview);
    }
    if let Some(preview) = cached {
        // Fit the authored aspect ratio inside the preview area.
        let width = ui.available_width().min(240.0);
        let longest = extent[0].max(extent[1]);
        let [w, h] = extent.map(|side| side / longest);
        let scale = (f64::from(width.max(1.0)) / w).min(112.0 / h);
        let size = egui::vec2((w * scale).max(1.0) as f32, (h * scale).max(1.0) as f32);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(rect);
        const TILE: f32 = 8.0;
        for y in 0..(size.y / TILE).ceil() as usize {
            for x in 0..(size.x / TILE).ceil() as usize {
                let origin = rect.min + egui::vec2(x as f32, y as f32) * TILE;
                let gray = if (x + y) % 2 == 0 { 150 } else { 190 };
                painter.rect_filled(
                    egui::Rect::from_min_size(origin, egui::vec2(TILE, TILE)),
                    0.0,
                    egui::Color32::from_gray(gray),
                );
            }
        }
        painter.image(
            preview.texture.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}
