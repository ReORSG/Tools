use super::effect::decode_editor_effect;
use super::{
    normalize_editor, normalize_effect, validate_name, EditorFormation, EditorPosition, HEADERS,
    MAX_BYTES, MAX_ROWS,
};
use crate::{canonical, csv, Result};
use std::collections::BTreeSet;

pub fn normalize_named(text: &str, protect_formulas: bool, sequential: bool) -> Result<String> {
    normalize_rows(text, protect_formulas, sequential, true)
}

pub fn normalize(text: &str, protect_formulas: bool, sequential: bool) -> Result<String> {
    normalize_rows(text, protect_formulas, sequential, false)
}

fn normalize_rows(
    text: &str,
    protect_formulas: bool,
    sequential: bool,
    check_name: bool,
) -> Result<String> {
    let mut rows = csv::records(text, &HEADERS, MAX_BYTES, MAX_ROWS, false)?;
    if rows.is_empty() {
        return Err("編成データが1件以上必要です".into());
    }
    let mut ids = BTreeSet::new();
    for (idx, row) in rows.iter_mut().enumerate() {
        let id = canonical(&row[0], 0, u32::MAX as u64)?;
        if !ids.insert(id) || (sequential && id != idx as u64 + 1) {
            return Err(format!("{}行目: ID重複または連番不正", idx + 2));
        }
        if check_name {
            validate_name(&row[1]).map_err(|error| format!("{}行目: {error}", idx + 2))?;
        }
        for (i, max) in [(1, 20), (2, 256)] {
            let value = &mut row[i];
            if protect_formulas && dangerous_text(value) {
                value.insert(0, '\'');
            }
            let len = value.encode_utf16().count();
            if len > max || (i == 1 && len == 0) {
                return Err(format!(
                    "{}行目の{}: 長さは{}～{max}文字（UTF-16単位）が必要です。実際: {len}文字",
                    idx + 2,
                    HEADERS[i],
                    usize::from(i == 1)
                ));
            }
        }
        let mut pairs = Vec::new();
        let mut previous = 0;
        for p in (3..13).step_by(2) {
            let (slot, effect) = (&row[p], &row[p + 1]);
            if slot.is_empty() && effect.is_empty() {
                continue;
            }
            let n = canonical(slot, 1, 9)?;
            if n <= previous {
                return Err("GridIDは重複のない昇順が必要です".into());
            }
            previous = n;
            pairs.push(slot.clone());
            pairs.push(normalize_effect(effect)?);
        }
        if pairs.is_empty() {
            return Err("1～5マスが必要です".into());
        }
        pairs.resize(10, String::new());
        row[3..].clone_from_slice(&pairs);
    }
    csv::encode(&HEADERS, &rows, true, true, MAX_BYTES)
}

fn dangerous_text(text: &str) -> bool {
    text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .starts_with(['=', '+', '-', '@'])
}

pub fn formula_text(text: &str) -> String {
    if dangerous_text(text) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}
fn restore_text(text: &str) -> String {
    text.strip_prefix('\'')
        .filter(|value| dangerous_text(value))
        .unwrap_or(text)
        .to_owned()
}

pub fn editor_csv(values: Vec<EditorFormation>, bom: bool) -> Result<String> {
    let mut rows = Vec::new();
    for value in normalize_editor(values, false)? {
        let (name, description) = (formula_text(&value.name), formula_text(&value.description));
        if name.encode_utf16().count() > 20 || description.encode_utf16().count() > 256 {
            return Err("Formula protection exceeds UTF-16 text limit".into());
        }
        let mut cells = vec![value.id.to_string(), name, description];
        for position in value.positions {
            cells.push(position.grid.to_string());
            cells.push(position.effect.encode()?);
        }
        cells.resize(HEADERS.len(), String::new());
        rows.push(cells);
    }
    csv::encode(&HEADERS, &rows, bom, true, MAX_BYTES)
}

pub fn editor_import(text: &str) -> Result<Vec<EditorFormation>> {
    import_editor(text, true)
}

pub fn editor_import_draft(text: &str) -> Result<Vec<EditorFormation>> {
    import_editor(text, false)
}

fn import_editor(text: &str, required: bool) -> Result<Vec<EditorFormation>> {
    let rows = csv::parse_editor(text, MAX_BYTES, MAX_ROWS)?;
    let mut rows = rows
        .into_iter()
        .filter(|row| row.iter().any(|cell| !cell.is_empty()));
    if rows.next().is_none_or(|header| header != HEADERS) {
        return Err("Invalid formation CSV header".into());
    }
    let mut formations = Vec::new();
    for row in rows {
        if row.len() != HEADERS.len() {
            return Err("Invalid formation CSV column count".into());
        }
        let mut positions = vec![];
        for column in (3..HEADERS.len()).step_by(2) {
            let (grid, code) = (row[column].trim(), row[column + 1].trim());
            if grid.is_empty() && code.is_empty() {
                continue;
            }
            positions.push(EditorPosition {
                grid: canonical(grid, 1, 9)? as u8,
                effect: decode_editor_effect(code)?,
            });
        }
        let mut value = EditorFormation {
            id: canonical(row[0].trim(), 0, u32::MAX as u64)? as u32,
            name: restore_text(&row[1]),
            description: restore_text(&row[2]),
            positions,
        };
        value.normalize(required)?;
        formations.push(value);
    }
    if formations.is_empty() {
        return Err("Formation CSV has no rows".into());
    }
    Ok(formations)
}
