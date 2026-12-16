use scene_logic::document::{SceneDocument, attached_text, button_transitions};
use scene_logic::migration::{
    Candidate, Identity, MigrationError, Source, choose_source, generated_images, generated_path,
    legacy_rgba_header, parse_legacy_identifier, rewrite_generated_sources, source_identity,
    upgrade_document_with_limit,
};
use scene_logic::uv::{TextureSize, UvRect};
use serde_json::Value;
use serde_json::json;
use std::fmt::Write;

pub fn preview_document(input: &str, limit: usize) -> Result<String, String> {
    let (document, _) =
        upgrade_document_with_limit(input, limit).map_err(|error| format!("{error:?}"))?;
    let scene: SceneDocument =
        serde_json::from_value(document.clone()).map_err(|error| error.to_string())?;
    let layout = scene.layout().map_err(|error| format!("{error:?}"))?;
    button_transitions(&layout)
        .map_err(|(reference, error)| format!("{}: {error:?}", reference.as_str()))?;
    attached_text(&layout).map_err(|error| format!("Invalid Scene attached text: {error:?}"))?;
    scene
        .scroll_group_bindings()
        .map_err(|error| format!("Invalid Scene scroll group: {error:?}"))?;
    let layers: Vec<_> = layout
        .layers
        .iter()
        .map(|reference| reference.as_str())
        .collect();
    let diagnostics = super::load_plan::diagnostics_for_layout(&scene, &layout);
    Ok(json!({"data": document, "layers": layers, "diagnostics": diagnostics}).to_string())
}

pub fn generated_references(input: &str) -> Result<String, String> {
    let paths: Vec<Option<String>> =
        serde_json::from_str(input).map_err(|error| error.to_string())?;
    let indices: Vec<_> = paths
        .iter()
        .enumerate()
        .filter_map(|(index, path)| {
            path.as_deref()
                .filter(|path| generated_path(path))
                .map(|_| index)
        })
        .collect();
    serde_json::to_string(&indices).map_err(|error| error.to_string())
}

pub fn generated_document_references(input: &str, limit: usize) -> Result<String, String> {
    let document = scene_logic::json::parse_value_with_limit(input, limit)?;
    let references: Vec<_> = scene_logic::migration::generated_references(&document).collect();
    serde_json::to_string(&references).map_err(|error| error.to_string())
}

pub fn generated_image_records(input: &str, limit: usize) -> Result<String, String> {
    let (document, _) =
        upgrade_document_with_limit(input, limit).map_err(|error| format!("{error:?}"))?;
    let records = generated_images(&document)
        .map_err(|error| format!("{}: {:?}", error.pointer, error.issue))?;
    let entries: Vec<_> = records
        .into_iter()
        .map(|entry| (entry.pointer, entry.record))
        .collect();
    serde_json::to_string(&entries).map_err(|error| error.to_string())
}

pub fn generated_rgba_headers(input: &str) -> Result<String, String> {
    let sizes = scene_logic::json::parse_value(input)?;
    let sizes = sizes.as_array().ok_or("Invalid generated image sizes")?;
    let headers: Result<Vec<_>, _> = sizes
        .iter()
        .map(|size| image_size(size).map(legacy_rgba_header))
        .collect();
    serde_json::to_string(&headers?).map_err(|error| error.to_string())
}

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
        Identity::Rgba { size, sha256 } => {
            json!([size.extent().map(|axis| axis as u32), hex(&sha256)])
        }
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

pub fn select_generated_source(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    Ok(select_source(&request)?.to_string())
}

pub fn select_generated_sources(input: &str) -> Result<String, String> {
    let requests = scene_logic::json::parse_value(input)?;
    let requests = requests
        .as_array()
        .ok_or("Invalid migration selection batch")?;
    let results: Vec<_> = requests
        .iter()
        .map(|request| match select_source(request) {
            Ok(source) => json!({"source": source}),
            Err(error) => json!({"error": error}),
        })
        .collect();
    serde_json::to_string(&results).map_err(|error| error.to_string())
}

fn select_source(request: &Value) -> Result<Value, String> {
    let key = &request["key"];
    let identity = if key[0].is_null() {
        Identity::LegacyFilename(legacy_id(&key[1])?)
    } else {
        Identity::Rgba {
            size: image_size(&key[0])?,
            sha256: digest(&key[1])?,
        }
    };
    let entries = request["candidates"]
        .as_array()
        .ok_or("Invalid migration candidates")?;
    let candidates = entries
        .iter()
        .map(candidate)
        .collect::<Result<Vec<_>, _>>()?;
    let explicit = if request["choice"].is_null() {
        None
    } else {
        Some(source(&request["choice"]).map_err(|_| "InvalidChoice")?)
    };
    let selected =
        choose_source(identity, &candidates, explicit).map_err(|error| format!("{error:?}"))?;
    Ok(json!({
        "type": "plist_sprite",
        "plist": selected.plist,
        "sprite": selected.sprite,
        "texture": if selected.embedded { "embedded" } else { "external" },
    }))
}

fn image_size(value: &Value) -> Result<TextureSize, &'static str> {
    let axis = |index: usize| {
        value[index]
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .ok_or("Invalid generated image size")
    };
    TextureSize::new(axis(0)?, axis(1)?).ok_or("Invalid generated image size")
}

fn digest(value: &Value) -> Result<[u8; 32], &'static str> {
    super::fingerprint::digest(value.as_str().ok_or("Invalid generated image digest")?)
}

fn legacy_id(value: &Value) -> Result<[u8; 16], &'static str> {
    let text = value.as_str().ok_or("Invalid legacy image identifier")?;
    parse_legacy_identifier(text).map_err(|_| "Invalid legacy image identifier")
}

fn source(value: &Value) -> Result<Source<'_>, &'static str> {
    if value.as_object().is_none_or(|fields| fields.len() != 4) || value["type"] != "plist_sprite" {
        return Err("Invalid migration source");
    }
    let embedded = match value["texture"].as_str() {
        Some("embedded") => true,
        Some("external") => false,
        _ => return Err("Invalid migration texture"),
    };
    Ok(Source {
        plist: value["plist"].as_str().ok_or("Invalid migration plist")?,
        sprite: value["sprite"].as_str().ok_or("Invalid migration sprite")?,
        embedded,
    })
}

fn candidate(value: &Value) -> Result<Candidate<'_>, &'static str> {
    Ok(Candidate {
        source: source(&value["source"])?,
        restored_size: image_size(&value["size"])?,
        rgba_sha256: digest(&value["sha256"])?,
        legacy_identifier: (!value["legacy"].is_null())
            .then(|| legacy_id(&value["legacy"]))
            .transpose()?,
    })
}

pub fn rewrite_sources(input: &str, document_limit: usize) -> Result<String, String> {
    let (document, replacements) = input
        .split_once('\n')
        .ok_or("Missing generated source replacements")?;
    let (document, _) = upgrade_document_with_limit(document, document_limit)
        .map_err(|error| format!("{error:?}"))?;
    let replacements = scene_logic::json::parse_value(replacements)?;
    let replacements = replacements
        .as_object()
        .ok_or("Invalid source replacements")?;
    let mut used = 0;
    let updated = rewrite_generated_sources(&document, |pointer, file, _| {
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
