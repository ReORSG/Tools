use super::*;
use scene_logic::{
    asset::{AssetPath, ImageSource, PathUse},
    edit::Kind,
};
use serde_json::json;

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
                let kind = KINDS[self.create_kind].1;
                if previous_kind != self.create_kind {
                    self.create_path.clear();
                    self.create_key.clear();
                    self.create_sprite.clear();
                    self.create_name.clear();
                }
                if self.create_name.is_empty() && kind != Kind::Background {
                    self.create_name = new_name(scene, kind, KINDS[self.create_kind].0);
                }
                if kind != Kind::Background {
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
        let [x, y] = self.create_position.unwrap_or([0.0; 2]);
        let mut record = json!({"px":x,"py":y,"sx":1,"sy":1,"rotate":0});
        let source = if path.is_one_of(&["plist"]) {
            json!({"source":{"type":"plist_sprite","plist":self.create_path,"sprite":self.create_sprite}})
        } else {
            json!({"file":self.create_path,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}})
        };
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
                record = json!({"file":self.create_path});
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
        let next = scene
            .insert_root(
                &reference,
                record,
                scene_logic::layout::LoadingFlags::default(),
            )
            .map_err(|e| format!("{e:?}"))?;
        self.selected = Some(reference);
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
    let size = scene_logic::uv::TextureSize::new(pixels.size[0], pixels.size[1])
        .ok_or("Invalid texture")?;
    let window = scene_logic::document::window_conversion_defaults(record, size)
        .map_err(|e| format!("{e:?}"))?;
    record["size"] = json!({"width":window.size[0],"height":window.size[1]});
    record["slice"] = json!({"left":window.edges[0][0],"right":window.edges[0][1],"top":window.edges[1][0],"bottom":window.edges[1][1]});
    record["slice_mode"] = json!(match window.mode {
        scene_logic::window::SliceMode::Nine => "nine",
        scene_logic::window::SliceMode::Horizontal => "horizontal",
        scene_logic::window::SliceMode::Vertical => "vertical",
    });
    record["fill"] = json!("repeat");
    record["alpha"] = json!("source");
    Ok(())
}
