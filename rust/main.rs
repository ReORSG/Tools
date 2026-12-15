use std::io::{self, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    let limit = scene_logic::json::MAX_JSON_BYTES;
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_string(&mut input)?;
    let (document, _) = scene_logic::migration::upgrade_document(&input)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{error:?}")))?;
    io::stdout()
        .lock()
        .write_all(document.to_string().as_bytes())?;
    Ok(())
}
