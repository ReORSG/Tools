use super::*;
impl MasterEditor {
    pub(super) fn chara_no_label(&self, id: &str) -> String {
        character_name_id(id)
            .and_then(|id| tools_core::character::character_id(id, None).ok())
            .and_then(|(_, _, base)| {
                tools_core::character::chara_no(&self.collections[base.to_string()]).ok()
            })
            .unwrap_or_else(|| "未解決".to_owned())
    }

    pub(super) fn show_row_icon(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        row: &[String],
    ) {
        let column = if document.editor == Editor::OfflineItem {
            "IconFileName"
        } else {
            "IconID"
        };
        if let Some(index) = columns.iter().position(|name| *name == column) {
            self.show_icon(ui, document, &row[index]);
        }
    }

    fn show_icon(&mut self, ui: &mut egui::Ui, document: &Document, value: &str) {
        let name = match document.editor {
            Editor::OfflineItem => {
                if value.is_empty() {
                    self.icon_preview = None;
                    ui.label("アイコン未設定");
                    return;
                }
                value.to_owned()
            }
            Editor::Skill | Editor::Tactics => {
                let Ok(id) = value.parse::<u32>() else {
                    self.icon_preview = None;
                    return;
                };
                if document.editor == Editor::Skill {
                    format!("skill_icon_{id:04}.png")
                } else {
                    format!("tactics_icon{id:05}_0.png")
                }
            }
            _ => return,
        };
        let root = document.root();
        if self.icon_preview.as_ref().is_none_or(|preview| {
            preview.root != root || preview.name != name || preview.editor != document.editor
        }) {
            let texture = load_master_icon(
                ui.ctx(),
                root,
                &name,
                document.editor == Editor::OfflineItem,
            );
            self.icon_preview = Some(MasterIcon {
                editor: document.editor,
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
        if let Some(id) = character_name_id(id) {
            if refresh
                && let Ok((_, _, base)) = tools_core::character::character_id(id, None)
                && let Some(records) = self.collections.as_object_mut()
            {
                records.remove(&base.to_string());
            }
            master::load_character_records(document.root(), &[id], &mut self.collections);
        }
        ui.label(format!("charaNo: {}", self.chara_no_label(id)));
        if refresh || self.preview_identity.as_ref() != Some(&identity) {
            self.character_preview = Default::default();
            self.preview_error.clear();
            self.preview_identity = Some(identity);
            let result = (|| -> Result<(), String> {
                let id = character_name_id(id).ok_or("CharacterIDが不正です。")?;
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
    exact: bool,
) -> Result<egui::TextureHandle, String> {
    use scene_logic::asset::{AssetPath, ImageSource, PathUse};
    if name.contains(['/', '\\', ':', '?', '#', '%'])
        || name.chars().any(char::is_control)
        || !name
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.trim().is_empty() && !ext.trim().is_empty())
    {
        return Err("IconFileName が不正です".into());
    }
    let names = crate::animation_view::asset_names(root)?;
    let paths = names
        .get(&name.to_ascii_lowercase())
        .ok_or("アイコン素材が見つかりません")?;
    let candidates: Vec<_> = paths
        .iter()
        .filter(|path| !exact || path.rsplit('/').next() == Some(name))
        .collect();
    if candidates.is_empty() {
        return Err("アイコン素材が見つかりません".into());
    }
    let [file] = candidates.as_slice() else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_icon_is_resolved_by_exact_filename_and_rejects_ambiguous_paths() {
        let root = std::env::temp_dir().join(format!("tools-item-icon-{}", std::process::id()));
        let assets = root.join("assets");
        std::fs::create_dir_all(assets.join("first")).unwrap();
        let (_, png) = tools_platform::invoke(
            &json!({"root":root,"operation":"image_encode","dimensions":[1,1]}),
            &[255u8, 0, 0, 255][..],
        )
        .unwrap();
        std::fs::write(assets.join("first/Test.png"), &png).unwrap();
        let ctx = egui::Context::default();
        assert!(load_master_icon(&ctx, &root, "Test.png", true).is_ok());
        assert!(load_master_icon(&ctx, &root, "test.png", true).is_err());
        assert!(load_master_icon(&ctx, &root, "../Test.png", true).is_err());
        std::fs::create_dir_all(assets.join("second")).unwrap();
        std::fs::write(assets.join("second/Test.png"), &png).unwrap();
        crate::animation_view::clear_asset_names();
        assert!(load_master_icon(&ctx, &root, "Test.png", true).is_err());
        std::fs::remove_dir_all(root).unwrap();
        crate::animation_view::clear_asset_names();
    }

    #[test]
    fn character_number_label_preserves_original_token_for_composite_ids() {
        let editor = MasterEditor {
            collections: json!({"1234":{"charaNo":"02007"}, "1235":{"charaNo":2008}}),
            ..Default::default()
        };
        assert_eq!(editor.chara_no_label("1301234"), "02007");
        assert_eq!(editor.chara_no_label("11235"), "2008");
        assert!(tools_core::character::chara_no(&json!({"charaNo":true})).is_err());
    }
}
