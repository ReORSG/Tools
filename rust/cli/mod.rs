use crate::resources::plist;
use std::io::{self, Read, Write};
mod commands;
mod input;
mod worker;

pub(super) fn run() -> io::Result<()> {
    let mut input = String::new();
    let operation = std::env::args().nth(1);
    if operation.as_deref() == Some("--preview-worker") {
        return worker::run(io::stdin().lock(), io::stdout().lock());
    }
    let plist = match operation.as_deref() {
        Some("decode-binary-plist") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::Document,
        )),
        Some("read-binary-atlas") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::Atlas,
        )),
        Some("check-binary-scene-atlas") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::SceneAtlas,
        )),
        Some("decode-xml-plist") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::Document,
        )),
        Some("read-xml-atlas") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::Atlas,
        )),
        Some("check-xml-scene-atlas") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::SceneAtlas,
        )),
        _ => None,
    };
    if let Some(document) = plist {
        return serde_json::to_writer(io::stdout().lock(), &document?).map_err(io::Error::other);
    }
    let limit = input::limit(operation.as_deref());
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_string(&mut input)?;
    if input.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SceneLogic input size limit exceeded",
        ));
    }
    let output = commands::dispatch(operation.as_deref(), &input, limit)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
