use std::{collections::BTreeMap, path::Path};
use tools_core::motion_edit;
use tools_platform::{path, read};
pub fn motion_encode(root: &Path, text: &str) -> Result<String, String> {
    let project = tools_core::json::parse(text.as_bytes(), tools_platform::write::MAX_WRITE)?;
    let mut observed = BTreeMap::new();
    if let Some(assets) = project["assets"].as_object() {
        for asset in assets.values() {
            for entry in
                std::iter::once(asset).chain(asset["dependencies"].as_array().into_iter().flatten())
            {
                if let Some(file) = entry["local_path"].as_str()
                    && file.starts_with("assets/")
                    && path::resolve(root, file, true).is_ok()
                {
                    observed.insert(
                        file.to_owned(),
                        read::hash_at(root, file).map_err(|e| e.to_string())?,
                    );
                }
            }
        }
    }
    let issues = motion_edit::validate_project(&project, &observed, false);
    if let Some(issue) = issues.iter().find(|issue| issue.level == "error") {
        return Err(format!("{}: {}", issue.source_path, issue.message_ja));
    }
    serde_json::to_string_pretty(&project).map_err(|e| e.to_string())
}
