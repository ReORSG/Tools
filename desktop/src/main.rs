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
    let result = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--export-public") => {
            tools_desktop::publication::export_command(args).map(|count| println!("{count}"))
        }
        Some("--scene-references") => scene_references(args),
        _ => return shell::run(),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
    Ok(())
}

// The WebView host exchanges JSON over stdin so the same asset resolver and
// original-byte hashing rules apply to both editors, even for large Scenes.
fn scene_references(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<(), String> {
    use std::io::{self, Read};
    let operation = args.next().ok_or("Missing Scene reference operation")?;
    let root = std::path::PathBuf::from(args.next().ok_or("Missing workspace root")?);
    let convert = match operation.to_str() {
        Some("encode") => tools_desktop::encode_wire_scene,
        Some("resolve") => tools_desktop::resolve_wire_scene,
        _ => return Err("Invalid Scene reference operation".into()),
    };
    let limit = tools_platform::read::MAX_READ;
    let mut bytes = Vec::new();
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    let document = tools_core::json::parse(&bytes, limit)?;
    let result = convert(&root, document)?;
    serde_json::to_writer(io::stdout().lock(), &result).map_err(|error| error.to_string())
}
