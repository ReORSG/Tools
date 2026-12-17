mod formation_view;
mod master_view;
mod quest_view;
use eframe::egui;
use std::path::PathBuf;
use tools_desktop::{Document, Editor};

struct App {
    root: Option<PathBuf>,
    editor: Editor,
    files: Vec<String>,
    document: Option<Document>,
    status: String,
    waves: quest_view::WaveEditor,
    formations: formation_view::FormationEditor,
    master: master_view::MasterEditor,
}

impl App {
    fn refresh(&mut self) {
        self.files.clear();
        if let Some(root) = &self.root {
            match self.editor.files(root) {
                Ok(files) => self.files = files,
                Err(error) => self.status = error,
            }
        }
    }

    fn dirty(&self) -> bool {
        self.document.as_ref().is_some_and(Document::dirty)
    }

    fn allow_leave(&self) -> bool {
        !self.dirty()
            || rfd::MessageDialog::new()
                .set_title("未保存の変更")
                .set_description("未保存の変更を破棄しますか？")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
}

impl App {
    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("作業フォルダーを開く").clicked()
                    && self.allow_leave()
                    && let Some(root) = rfd::FileDialog::new().pick_folder()
                {
                    self.root = Some(root);
                    self.document = None;
                    self.refresh();
                }
                if let Some(root) = &self.root {
                    ui.label(root.display().to_string());
                }
            });
            ui.horizontal(|ui| {
                for editor in Editor::ALL {
                    if ui
                        .selectable_label(self.editor == editor, editor.label())
                        .clicked()
                        && editor != self.editor
                        && self.allow_leave()
                    {
                        self.editor = editor;
                        self.document = None;
                        self.refresh();
                    }
                }
            });
        });
    }

    fn files_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("files").show(ctx, |ui| {
            ui.heading("ファイル");
            if ui.button("再読み込み").clicked() {
                self.refresh();
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for file in &self.files {
                    let selected = self.document.as_ref().is_some_and(|d| d.file == *file);
                    if ui.selectable_label(selected, file).clicked()
                        && !selected
                        && self.allow_leave()
                    {
                        match Document::open(self.root.as_ref().unwrap(), self.editor, file) {
                            Ok(document) => {
                                self.document = Some(document);
                                self.status.clear();
                            }
                            Err(error) => self.status = error,
                        }
                    }
                }
            });
        });
    }

    fn document_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(document) = &mut self.document {
                ui.heading(&document.file);
                if document.editor == Editor::Quest {
                    self.waves.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Formation {
                    self.formations.show(ui, document, &mut self.status);
                }
                if tools_desktop::master::name(document.editor).is_some() {
                    self.master.show(ui, document, &mut self.status);
                }
                if document.editor == Editor::Scene {
                    ui.label("Scene の閲覧・構造検証（素材検証の接続後に保存を有効化します）");
                }
                if document.dirty() {
                    ui.label("未保存の変更");
                }
                if ui.button("検証").clicked() {
                    self.status = document
                        .validate()
                        .map(|_| "検証に成功しました".into())
                        .unwrap_or_else(|e| e);
                }
                if ui
                    .add_enabled(
                        document.dirty() && document.editor != Editor::Scene && document.writable(),
                        egui::Button::new("保存"),
                    )
                    .clicked()
                    && rfd::MessageDialog::new()
                        .set_title("ファイルの保存")
                        .set_description(
                            "選択中のファイルを上書きしますか？ バックアップが保存されます。",
                        )
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                {
                    self.status = tools_desktop::backup_stamp()
                        .and_then(|stamp| document.save(&stamp))
                        .map(|_| "保存しました".into())
                        .unwrap_or_else(|error| error);
                }
                let editable = document.editor != Editor::Scene && document.writable();
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut document.text)
                            .id_salt(&document.file)
                            .code_editor()
                            .interactive(editable)
                            .desired_width(f32::INFINITY)
                            .desired_rows(30),
                    );
                });
            } else {
                ui.heading("作業フォルダーとファイルを選択してください");
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_leave() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.menu(ctx);
        self.files_panel(ctx);
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
        });
        self.document_panel(ctx);
    }
}

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "Tools",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Wgpu,
            viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            configure_fonts(&creation.egui_ctx);
            Ok(Box::new(App {
                root: None,
                editor: Editor::Quest,
                files: vec![],
                document: None,
                status: String::new(),
                waves: Default::default(),
                formations: Default::default(),
                master: Default::default(),
            }))
        }),
    )
}

fn configure_fonts(ctx: &egui::Context) {
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("WINDIR") {
        let path = PathBuf::from(windows).join("Fonts").join("meiryo.ttc");
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            let name = "system-japanese".to_owned();
            fonts
                .font_data
                .insert(name.clone(), egui::FontData::from_owned(bytes).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
            ctx.set_fonts(fonts);
        }
    }
    #[cfg(not(windows))]
    let _ = ctx;
}
