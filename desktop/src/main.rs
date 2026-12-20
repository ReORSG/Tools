mod asset_views;
mod editors;
mod motion;
mod publishing;
mod quests;
mod scene_view;
mod shell;
mod widgets;

use asset_views::{animation_view, asset_browser, atlas_view, gpu_canvas};
use quests::quest_view;
use widgets::{json_editor, json_form, list_ui};

fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--export-public") {
        match tools_desktop::publication::export_command(args) {
            Ok(count) => println!("{count}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    shell::run()
}
