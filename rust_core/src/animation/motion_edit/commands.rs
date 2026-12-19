use super::identity::Ids;
use super::library::edit_library;
use super::presets::preset_edit;
use super::schema::obj;
use super::sequence::motion_edit;
use crate::Result;
use serde_json::Value;

/// Transactional: an error returns no partially modified project.
pub fn edit(project: &Value, op: &str, input: &Value, new_ids: Vec<String>) -> Result<Value> {
    obj(project)?;
    let mut p = project.clone();
    let mut ids = Ids::new(project, new_ids);
    if [
        "ensure_library",
        "add_preset",
        "activate_preview",
        "commit_preview",
        "storage",
    ]
    .contains(&op)
    {
        preset_edit(&mut p, op, input, &mut ids)?;
    } else if ["update_library", "approve_library"].contains(&op) {
        edit_library(&mut p, op, input, &mut ids)?;
    } else {
        motion_edit(&mut p, op, input, &mut ids)?;
    }
    Ok(p)
}
