use scene_logic::migration::{
    Identity, MigrationError, Source, rewrite_generated_sources, source_identity,
};
use scene_logic::uv::{TextureSize, UvRect};
use serde_json::json;
use std::fmt::Write;

pub fn generated_identity(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let file = request["file"]
        .as_str()
        .ok_or("Invalid generated source path")?;
    let uv = if request["uv"].is_null() {
        None
    } else {
        let component = |key| {
            request["uv"][key]
                .as_f64()
                .ok_or("Invalid generated source UV")
        };
        Some(
            UvRect::new([
                component("u0")?,
                component("v0")?,
                component("u1")?,
                component("v1")?,
            ])
            .ok_or("Invalid generated source UV")?,
        )
    };
    let decoded = if request["decoded"].is_null() {
        None
    } else {
        let dimensions = |axis| {
            request["decoded"]["size"][axis]
                .as_u64()
                .and_then(|dim| u32::try_from(dim).ok())
                .ok_or("Invalid generated image size")
        };
        let size = TextureSize::new(dimensions(0_usize)?, dimensions(1_usize)?)
            .ok_or("Invalid generated image size")?;
        let sha256 = super::fingerprint::digest(
            request["decoded"]["sha256"]
                .as_str()
                .ok_or("Invalid generated image digest")?,
        )?;
        Some((size, sha256))
    };
    let identity = source_identity(file, uv, decoded).map_err(|error| format!("{error:?}"))?;
    let result = match identity {
        Identity::Rgba { size, sha256 } => json!([size.extent(), hex(&sha256)]),
        Identity::LegacyFilename(id) => json!([null, hex(&id)]),
    };
    Ok(result.to_string())
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to String");
    }
    text
}

pub fn rewrite_sources(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let replacements = request["replacements"]
        .as_object()
        .ok_or("Invalid source replacements")?;
    let mut used = 0;
    let updated = rewrite_generated_sources(&request["document"], |pointer, file, _| {
        let entry = replacements
            .get(pointer)
            .ok_or(MigrationError::NoCandidate)?;
        if entry["file"].as_str() != Some(file) || entry["source"]["type"] != "plist_sprite" {
            return Err(MigrationError::InvalidChoice);
        }
        let source = &entry["source"];
        let embedded = match source["texture"].as_str() {
            Some("embedded") => true,
            Some("external") => false,
            _ => return Err(MigrationError::InvalidChoice),
        };
        used += 1;
        Ok(Source {
            plist: source["plist"]
                .as_str()
                .ok_or(MigrationError::InvalidChoice)?,
            sprite: source["sprite"]
                .as_str()
                .ok_or(MigrationError::InvalidChoice)?,
            embedded,
        })
    })
    .map_err(|error| format!("{}: {:?}", error.pointer, error.issue))?;
    if used != replacements.len() {
        return Err("Unused generated source replacement".into());
    }
    Ok(updated.to_string())
}
