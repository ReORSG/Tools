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
                    app.root = Some(root);
                    app.restore_workspace();
                }
                Err(error) => app.status = error,
            }
            Ok(Box::new(app))
        }),
    )
}
