use crate::atlas_view::AtlasView;
use eframe::egui;
use serde_json::Value;
use std::path::Path;

pub(super) struct EnemyAsset {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) path: String,
}

impl EnemyAsset {
    pub(super) fn from_catalog(row: &Value) -> Option<Self> {
        Some(Self {
            id: row["id"].as_u64()?,
            name: row["name"].as_str()?.to_owned(),
            path: row["path"].as_str()?.to_owned(),
        })
    }
}

#[derive(Default)]
pub(super) struct SpritePreview {
    viewer: AtlasView,
    path: Option<String>,
    error: String,
}

impl SpritePreview {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        id: u64,
        path: Option<&str>,
        candidate: bool,
    ) {
        let label = if candidate {
            "配置候補"
        } else {
            "配置済み"
        };
        egui::CollapsingHeader::new(format!("{label}のプレビュー・敵ID {id}"))
            .id_salt("quest-enemy-sprite")
            .default_open(true)
            .show(ui, |ui| {
                let Some(path) = path else {
                    *self = Self::default();
                    ui.label("敵素材一覧に対応するExportJsonがありません。");
                    return;
                };
                let reload = ui.small_button("素材を再読込").clicked();
                if reload || self.path.as_deref() != Some(path) {
                    self.viewer = AtlasView::default();
                    self.path = Some(path.to_owned());
                    self.error = self.viewer.open(root, path).err().unwrap_or_default();
                }
                if self.error.is_empty() {
                    let mut error = String::new();
                    self.viewer.show(ui, root, &mut error);
                    if !error.is_empty() {
                        ui.label(error);
                    }
                } else {
                    ui.label(format!("{path}: {}", self.error));
                }
            });
    }
}
