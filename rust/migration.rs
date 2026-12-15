use scene_logic::migration::{MigrationError, Source, rewrite_generated_sources};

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
