use super::{
    App,
    appearance::{configure_fonts, configure_style},
    workspace,
};
use eframe::egui;

pub(crate) fn run() -> eframe::Result<()> {
    eframe::run_native(
        "Tools",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Wgpu,
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1480.0, 920.0])
                .with_min_inner_size([960.0, 640.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            configure_fonts(&creation.egui_ctx);
            configure_style(&creation.egui_ctx);
            let mut app = App::new();
            let source_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("Tools source root");
            match std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|exe| workspace::prepare(&workspace::application_root(&exe, source_root)))
            {
                Ok(root) => {
                    if let Err(error) = tools_desktop::scene_graph::initialize(&root) {
                        app.status = error;
                        app.notices.record(&app.status);
                    }
                    let (send, receive) = std::sync::mpsc::channel();
                    let dictionary_root = root.clone();
                    let ctx = creation.egui_ctx.clone();
                    std::thread::spawn(move || {
                        let _ = send.send(tools_desktop::dictionary::initialize(&dictionary_root));
                        ctx.request_repaint();
                    });
                    app.root = Some(root);
                    app.startup_dictionary = Some(receive);
                }
                Err(error) => app.status = error,
            }
            Ok(Box::new(app))
        }),
    )
}

impl App {
    pub(super) fn wait_for_dictionary(&mut self, ctx: &egui::Context) -> bool {
        use std::sync::mpsc::TryRecvError;

        let Some(pending) = &self.startup_dictionary else {
            return false;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("素材辞書を準備しています…");
                    });
                });
                return true;
            }
            Err(TryRecvError::Disconnected) => Err("辞書の生成処理が停止しました。".into()),
        };
        self.startup_dictionary = None;
        self.restore_workspace();
        if let Err(error) = result {
            self.status = format!("素材辞書を準備できませんでした。\n{error}");
        }
        false
    }
}
