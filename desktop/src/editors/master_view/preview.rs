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
        let Some(value) = row_icon_value(document.editor, columns, row) else {
            return;
        };
        match master_icon_filename(document.editor, value) {
            Ok(Some(name)) => {
                let texture = self.icon_texture(ui.ctx(), document, &name);
                ui.horizontal(|ui| {
                    match texture {
                        Ok(texture) => {
                            ui.add(egui::Image::new(&texture).max_size(egui::vec2(96.0, 96.0)));
                        }
                        Err(error) => {
                            ui.label(error);
                        }
                    }
                    ui.label(name);
                });
            }
            Ok(None) => {
                ui.label("アイコン未設定");
            }
            Err(error) => {
                ui.label(error);
            }
        }
    }

    pub(super) fn show_icon_thumbnail(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        columns: &[&str],
        row: &[String],
        row_height: f32,
    ) {
        let Some(value) = row_icon_value(document.editor, columns, row) else {
            return;
        };
        let size = egui::vec2(40.0, row_height);
        let result = master_icon_filename(document.editor, value).and_then(|name| {
            name.map(|name| {
                self.icon_texture(ui.ctx(), document, &name)
                    .map(|texture| (name, texture))
            })
            .transpose()
        });
        match result {
            Ok(Some((name, texture))) => {
                ui.add_sized(
                    size,
                    egui::Image::new(&texture).max_size(egui::vec2(28.0, 28.0)),
                )
                .on_hover_text(name);
            }
            Ok(None) => {
                ui.add_sized(size, egui::Label::new("-"));
            }
            Err(error) => {
                ui.add_sized(size, egui::Label::new("-"))
                    .on_hover_text(error);
            }
        }
    }

    fn icon_texture(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        name: &str,
    ) -> Result<egui::TextureHandle, String> {
        const MAX_CACHED_ICONS: usize = 64;
        let root = document.root();
        let previous = self.icon_previews.iter().position(|cached| {
            cached.root == root && cached.editor == document.editor && cached.name == name
        });
        let entry = if let Some(index) = previous {
            self.icon_previews.remove(index).expect("Cached icon index")
        } else {
            MasterIcon {
                editor: document.editor,
                root: root.to_owned(),
                name: name.to_owned(),
                texture: load_master_icon(ctx, root, name, true),
            }
        };
        let result = entry.texture.clone();
        if self.icon_previews.len() >= MAX_CACHED_ICONS {
            self.icon_previews.pop_front();
        }
        self.icon_previews.push_back(entry);
        result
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
        let refresh = ui.button("素材を再読込").clicked();
        let reload = refresh
            || !matches!(&self.preview_identity, Some((root, previous)) if root == document.root() && previous == id);
        if reload && let Some(id) = character_name_id(id) {
            if refresh
                && let Ok((_, _, base)) = tools_core::character::character_id(id, None)
                && let Some(records) = self.collections.as_object_mut()
            {
                records.remove(&base.to_string());
                self.refresh_character_labels = true;
            }
            master::load_character_records(document.root(), &[id], &mut self.collections);
        }
        ui.label(format!("charaNo: {}", self.chara_no_label(id)));
        if reload {
            self.character_preview = Default::default();
            self.preview_error.clear();
            self.preview_identity = Some((document.root().to_owned(), id.to_owned()));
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
pub(super) fn icon_column(editor: Editor) -> Option<&'static str> {
    match editor {
        Editor::OfflineItem => Some("IconFileName"),
        Editor::Skill | Editor::Tactics => Some("IconID"),
        _ => None,
    }
}

fn row_icon_value<'a>(editor: Editor, columns: &[&str], row: &'a [String]) -> Option<&'a str> {
    let column = icon_column(editor)?;
    let index = columns.iter().position(|name| *name == column)?;
    row.get(index).map(String::as_str)
}

fn master_icon_filename(editor: Editor, value: &str) -> Result<Option<String>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    if editor == Editor::OfflineItem {
        return Ok(Some(value.to_owned()));
    }
    let id = character_name_id(value).ok_or("IconID が不正です")?;
    Ok(match editor {
        Editor::Skill => Some(format!("skill_icon_{id:04}.png")),
        Editor::Tactics => Some(format!("tactics_icon{id:05}_0.png")),
        _ => None,
    })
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
        for name in ["skill_icon_0042.png", "tactics_icon00042_0.png"] {
            std::fs::write(assets.join("first").join(name), &png).unwrap();
        }
        let ctx = egui::Context::default();
        for (editor, expected) in [
            (Editor::Skill, "skill_icon_0042.png"),
            (Editor::Tactics, "tactics_icon00042_0.png"),
        ] {
            let columns = master::columns(editor).unwrap();
            let mut row = vec!["1".to_owned(); columns.len()];
            let index = columns
                .iter()
                .position(|column| *column == "IconID")
                .unwrap();
            row[index] = "0042".to_owned();
            let value = row_icon_value(editor, columns, &row).unwrap();
            let name = master_icon_filename(editor, value).unwrap().unwrap();
            assert_eq!(name, expected);
            assert!(load_master_icon(&ctx, &root, &name, true).is_ok());
            assert!(master_icon_filename(editor, "x").is_err());
            assert_eq!(master_icon_filename(editor, "").unwrap(), None);
        }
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
