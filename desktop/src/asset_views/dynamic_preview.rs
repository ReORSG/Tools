//! Transient authoring inputs for dynamic animation displays.
use super::animation_view::Animation;
use eframe::egui;
use scene_logic::{
    asset::{AssetPath, ImageSource, PathUse},
    export::DynamicDisplayKind,
    text::{FontRef, Label},
};
use std::{collections::BTreeMap, path::Path};
use tools_desktop::scene;

#[derive(Default)]
pub(super) struct Controls {
    rows: BTreeMap<String, Draft>,
}

struct Draft {
    image: String,
    text: String,
    font: String,
    font_size: u16,
    pivot: [f64; 2],
    status: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            image: String::new(),
            text: String::new(),
            font: String::new(),
            font_size: 32,
            pivot: [0.5, 0.5],
            status: String::new(),
        }
    }
}

impl Controls {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        animation: &mut Animation,
        next: &mut u32,
    ) {
        let slots: Vec<_> = animation
            .dynamic_slots()
            .map(|(bone, kind)| (bone.to_owned(), kind))
            .collect();
        egui::CollapsingHeader::new("動的表示用ボーン")
            .default_open(true)
            .show(ui, |ui| {
                for (bone, kind) in slots {
                    let draft = self.rows.entry(bone.clone()).or_default();
                    egui::CollapsingHeader::new(format!("{bone} / {}", label(kind)))
                        .id_salt(&bone)
                        .show(ui, |ui| {
                            ui.separator();
                            ui.label(format!("{bone} / {}", label(kind)));
                            if kind == DynamicDisplayKind::CharacterImage {
                                if ui.button("画像を選択").clicked() {
                                    choose(
                                        root,
                                        &mut draft.image,
                                        &mut draft.status,
                                        &["png", "jpg", "jpeg", "webp"],
                                    );
                                }
                                ui.label(&draft.image);
                            } else {
                                ui.text_edit_singleline(&mut draft.text);
                                if ui.button("フォントを選択").clicked() {
                                    choose(
                                        root,
                                        &mut draft.font,
                                        &mut draft.status,
                                        &["ttf", "otf", "ttc"],
                                    );
                                }
                                ui.label(&draft.font);
                                ui.add(
                                    egui::DragValue::new(&mut draft.font_size)
                                        .range(1..=512)
                                        .suffix(" px"),
                                );
                            }
                            ui.horizontal(|ui| {
                                ui.label("アンカー X / Y");
                                for value in &mut draft.pivot {
                                    ui.add(
                                        egui::DragValue::new(value).range(0.0..=1.0).speed(0.01),
                                    );
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("プレビューに反映").clicked() {
                                    let result = draft.pixels(root, kind).and_then(|pixels| {
                                        animation.set_dynamic_content(
                                            ui.ctx(),
                                            &bone,
                                            Some(pixels),
                                            draft.pivot,
                                            next,
                                        )
                                    });
                                    draft.status = result.err().unwrap_or_default();
                                }
                                if ui.button("解除").clicked() {
                                    draft.status = animation
                                        .set_dynamic_content(
                                            ui.ctx(),
                                            &bone,
                                            None,
                                            draft.pivot,
                                            next,
                                        )
                                        .err()
                                        .unwrap_or_default();
                                }
                            });
                            if !draft.status.is_empty() {
                                ui.colored_label(egui::Color32::LIGHT_RED, &draft.status);
                            }
                        });
                }
            });
    }
}

fn label(kind: DynamicDisplayKind) -> &'static str {
    match kind {
        DynamicDisplayKind::CharacterImage => "キャラクター画像",
        DynamicDisplayKind::ChainCount => "チェイン数",
        DynamicDisplayKind::PlayerName => "プレイヤー名",
    }
}

fn choose(root: &Path, value: &mut String, status: &mut String, extensions: &[&str]) {
    let Some(file) = rfd::FileDialog::new()
        .set_directory(root.join("assets"))
        .add_filter("Asset", extensions)
        .pick_file()
    else {
        return;
    };
    match tools_platform::path::relative(root, &file) {
        Ok(relative) if relative.starts_with("assets/") => {
            *value = format!("./{relative}");
            status.clear();
        }
        Ok(_) => *status = "Choose a file within assets".into(),
        Err(error) => *status = error.to_string(),
    }
}

impl Draft {
    fn pixels(&self, root: &Path, kind: DynamicDisplayKind) -> Result<scene::Pixels, String> {
        if kind == DynamicDisplayKind::CharacterImage {
            let path = AssetPath::new(&self.image, PathUse::Authoring)
                .map_err(|error| format!("{error:?}"))?;
            return scene::image(root, ImageSource::File { path, uv: None })
                .map(|(pixels, _)| pixels);
        }
        let font = FontRef::new(&self.font).map_err(|error| format!("{error:?}"))?;
        let label = Label::new(&self.text, [0.; 2], font, self.font_size, "#FFFFFFFF")
            .map_err(|error| format!("{error:?}"))?;
        scene::raster_label(root, label).map(|(_, pixels)| pixels)
    }
}
