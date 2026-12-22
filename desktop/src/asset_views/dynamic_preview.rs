//! Transient authoring inputs for dynamic animation displays.
use super::animation_view::Animation;
use eframe::egui;
use scene_logic::{
    export::DynamicDisplayKind,
    text::{FontRef, Label},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tools_desktop::scene;
use tools_platform::{path, read};

#[derive(Default)]
pub(super) struct Controls {
    rows: BTreeMap<String, Draft>,
}

struct Draft {
    image: Option<PathBuf>,
    text: String,
    font: String,
    font_size: u16,
    pivot: [f64; 2],
    status: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            image: None,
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
                                if ui.button("画像を選択").clicked()
                                    && let Some(file) =
                                        choose(root, &["png", "jpg", "jpeg", "webp"])
                                {
                                    draft.image = Some(file);
                                    draft.status.clear();
                                }
                                if let Some(file) = &draft.image {
                                    crate::list_ui::path_label(ui, &file.to_string_lossy());
                                }
                            } else {
                                ui.text_edit_singleline(&mut draft.text);
                                if ui.button("フォントを選択").clicked() {
                                    choose_font(root, &mut draft.font, &mut draft.status);
                                }
                                ui.label(&draft.font);
                                crate::widgets::numeric_input::drag(
                                    ui,
                                    &mut draft.font_size,
                                    |field| field.range(1..=512).suffix(" px"),
                                );
                            }
                            ui.horizontal(|ui| {
                                ui.label("アンカー X / Y");
                                for value in &mut draft.pivot {
                                    crate::widgets::numeric_input::drag(ui, value, |field| {
                                        field.range(0.0..=1.0).speed(0.01)
                                    });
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

fn choose(root: &Path, extensions: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(root.join("assets"))
        .add_filter("Asset", extensions)
        .pick_file()
}

fn choose_font(root: &Path, value: &mut String, status: &mut String) {
    let Some(file) = choose(root, &["ttf", "otf", "ttc"]) else {
        return;
    };
    let relative = root
        .canonicalize()
        .and_then(|root| path::relative(&root, &file.canonicalize()?));
    match relative {
        Ok(relative) if relative.starts_with("assets/") => {
            *value = format!("./{relative}");
            status.clear();
        }
        Ok(_) => *status = "assets内のフォントを選択してください。".into(),
        Err(error) => *status = format!("フォントはassets内から選択してください: {error}"),
    }
}

impl Draft {
    fn pixels(&self, root: &Path, kind: DynamicDisplayKind) -> Result<scene::Pixels, String> {
        if kind == DynamicDisplayKind::CharacterImage {
            let file = self.image.as_deref().ok_or("画像を選択してください。")?;
            let parent = file.parent().ok_or("画像の保存先を取得できません。")?;
            let name = file
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("画像のファイル名が不正です。")?;
            // The file dialog grants an explicit preview input, scoped to this single file.
            let bytes = read::read_at(parent, name, read::MAX_READ)
                .map_err(|error| format!("画像の読み込みに失敗しました: {error}"))?;
            return scene::decode(root, &bytes);
        }
        let font = FontRef::new(&self.font).map_err(|error| format!("{error:?}"))?;
        let label = Label::new(&self.text, [0.; 2], font, self.font_size, "#FFFFFFFF")
            .map_err(|error| format!("{error:?}"))?;
        scene::raster_label(root, label).map(|(_, pixels)| pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_image_can_be_outside_the_project_and_uses_canonical_root() {
        let directory =
            std::env::temp_dir().join(format!("tools-dynamic-image-{}", std::process::id()));
        let root = directory.join("project");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let (_, png) = tools_platform::invoke(
            &serde_json::json!({"root":root,"operation":"image_encode","dimensions":[2,2]}),
            &[255u8; 16][..],
        )
        .unwrap();
        for file in [
            root.join("assets/inside.png"),
            directory.join("outside.png"),
        ] {
            std::fs::write(&file, &png).unwrap();
            let draft = Draft {
                image: Some(file),
                ..Draft::default()
            };
            let pixels = draft
                .pixels(
                    &root.canonicalize().unwrap(),
                    DynamicDisplayKind::CharacterImage,
                )
                .unwrap();
            assert_eq!(pixels.size, [2, 2]);
            assert_eq!(pixels.rgba.as_slice(), &[255u8; 16]);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
