mod csv_io;
mod effect;

pub use csv_io::{
    editor_csv, editor_import, editor_import_draft, formula_text, normalize, normalize_named,
};
pub(crate) use effect::editor_redirect_amount;
pub use effect::{editor_effect_amount, EditorEffect};

use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub use game_logic::master_source::formation::HEADER as HEADERS;
pub const MAX_ROWS: usize = 100_000;
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
mod grid;
pub(crate) use grid::grid_edit;
const MAX_POSITIONS: usize = 5;
const GRID: std::ops::RangeInclusive<u8> = 1..=9;
pub use game_logic::master_source::formation::normalize_effect;

pub const NAME_SEPARATOR: &str = "★1";

pub fn validate_name(name: &str) -> Result<()> {
    let valid = name
        .rsplit_once(NAME_SEPARATOR)
        .is_some_and(|(base, number)| {
            !base.trim().is_empty()
                && !number.is_empty()
                && number.bytes().all(|digit| digit.is_ascii_digit())
        });
    if !valid {
        return Err("編成名には名前と、★1の後ろに続く半角数字が必要です。".into());
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
struct EditorPosition {
    grid: u8,
    #[serde(flatten)]
    effect: EditorEffect,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct EditorFormation {
    id: u32,
    name: String,
    description: String,
    positions: Vec<EditorPosition>,
}
impl EditorFormation {
    fn normalize(&mut self, required: bool) -> Result<()> {
        if self.name.encode_utf16().count() > 20
            || self.description.encode_utf16().count() > 256
            || (required && self.name.trim().is_empty())
        {
            return Err("Invalid formation name or description length".into());
        }
        if self.positions.len() > MAX_POSITIONS || (required && self.positions.is_empty()) {
            return Err("Invalid formation position count".into());
        }
        let mut used = BTreeSet::new();
        for position in &self.positions {
            if !GRID.contains(&position.grid) || !used.insert(position.grid) {
                return Err("Invalid or duplicate formation grid".into());
            }
            position.effect.validate()?;
        }
        self.positions.sort_by_key(|position| position.grid);
        Ok(())
    }
}

pub fn normalize_editor(
    mut values: Vec<EditorFormation>,
    required: bool,
) -> Result<Vec<EditorFormation>> {
    let mut ids = BTreeSet::new();
    for value in &mut values {
        value.normalize(required)?;
        if !ids.insert(value.id) {
            return Err("Duplicate formation ID".into());
        }
    }
    Ok(values)
}

pub fn reorder<T>(values: &mut [T], source: usize, target: usize) -> Result<()> {
    if source >= values.len() || target >= values.len() {
        return Err("Formation index out of bounds".into());
    }
    if source < target {
        values[source..=target].rotate_left(1);
    } else if source > target {
        values[target..=source].rotate_right(1);
    }
    Ok(())
}

fn renumber(values: &mut [EditorFormation]) -> Result<()> {
    if values.len() > u32::MAX as usize {
        return Err("Formation ID range exceeded".into());
    }
    // Formation IDs are one-based: ID = row index + 1.
    for (index, value) in values.iter_mut().enumerate() {
        value.id = (index + 1) as u32;
    }
    Ok(())
}

pub fn renumbered_csv(mut values: Vec<EditorFormation>, bom: bool) -> Result<String> {
    renumber(&mut values)?;
    editor_csv(values, bom)
}

pub fn editor_renumber(
    mut values: Vec<EditorFormation>,
    selection: Option<usize>,
) -> Result<serde_json::Value> {
    renumber(&mut values)?;
    let active = selection
        .and_then(|index| values.get(index))
        .map(|value| value.id);
    Ok(serde_json::json!({"formations":values,"active_id":active}))
}

pub fn editor_move(
    mut value: EditorFormation,
    source: u8,
    target: u8,
) -> Result<serde_json::Value> {
    if !GRID.contains(&source) || !GRID.contains(&target) || source == target {
        return Err("Invalid grid movement".into());
    }
    let from = value
        .positions
        .iter()
        .position(|p| p.grid == source)
        .ok_or("Source grid is empty")?;
    let to = value.positions.iter().position(|p| p.grid == target);
    if let Some(index) = to {
        value.positions[index].grid = source;
    }
    value.positions[from].grid = target;
    value.normalize(false)?;
    Ok(serde_json::json!({"formation":value,"swapped":to.is_some()}))
}
