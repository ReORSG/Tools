use super::*;
impl MasterEditor {
    pub(super) fn show_icon(&mut self, ui: &mut egui::Ui, document: &Document, value: &str) {
        let Ok(id) = value.parse::<u32>() else {
            self.icon_preview = None;
            return;
        };
        let name = match document.editor {
            Editor::Skill => format!("skill_icon_{id:04}.png"),
            Editor::Tactics => format!("tactics_icon{id:05}_0.png"),
            _ => return,
        };
        let root = document.root();
        if self
            .icon_preview
            .as_ref()
            .is_none_or(|preview| preview.root != root || preview.name != name)
        {
            let texture = load_master_icon(ui.ctx(), root, &name);
            self.icon_preview = Some(MasterIcon {
                root: root.to_owned(),
                name,
                texture,
            });
        }
        if let Some(preview) = &self.icon_preview {
            ui.horizontal(|ui| {
                match &preview.texture {
                    Ok(texture) => {
                        ui.add(egui::Image::new(texture).max_size(egui::vec2(96.0, 96.0)));
                    }
                    Err(error) => {
                        ui.label(error).on_hover_text(&preview.name);
                    }
                }
                ui.label(&preview.name);
            });
        }
    }
    pub(super) fn preview(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        id: &str,
        status: &mut String,
    ) {
        ui.separator();
        ui.strong("キャラクター素材プレビュー");
        let identity = (document.root().to_owned(), id.to_owned());
        let refresh = ui.button("素材を再読込").clicked();
        if refresh || self.preview_identity.as_ref() != Some(&identity) {
            self.character_preview = Default::default();
            self.preview_error.clear();
            self.preview_identity = Some(identity);
            let result = (|| -> Result<(), String> {
                let id = id.parse::<u32>().map_err(|_| "CharacterIDが不正です。")?;
                let (_, _, base) = tools_core::character::character_id(id, None)?;
                let file = format!("assets/memorial/json/collection/{base}.json");
                let bytes = tools_platform::read::read_at(
                    document.root(),
                    &file,
                    tools_platform::read::MAX_READ,
                )
                .map_err(|e| format!("{file}: {e}"))?;
                let record = tools_core::json::parse(&bytes, tools_platform::read::MAX_READ)?;
                let path = tools_core::character::preview_path(&record)?;
                self.character_preview.open(document.root(), &path)
            })();
            if let Err(error) = result {
                self.preview_error = error;
            }
        }
        if self.preview_error.is_empty() {
            self.character_preview.show(ui, document.root(), status);
        } else {
            ui.label(&self.preview_error);
        }
    }
}
fn load_master_icon(
    ctx: &egui::Context,
    root: &std::path::Path,
    name: &str,
) -> Result<egui::TextureHandle, String> {
    use scene_logic::asset::{AssetPath, ImageSource, PathUse};
    let names = crate::animation_view::asset_names(root)?;
    let paths = names.get(name).ok_or("アイコン素材が見つかりません")?;
    let [file] = paths.as_slice() else {
        return Err("同名のアイコン素材が複数あります".into());
    };
    let path = AssetPath::new(file, PathUse::Authoring).map_err(|e| format!("{e:?}"))?;
    let (pixels, _) = tools_desktop::scene::image(root, ImageSource::File { path, uv: None })?;
    Ok(ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(pixels.size.map(|n| n as usize), &pixels.rgba),
        egui::TextureOptions::LINEAR,
    ))
}
