use crate::{canonical, csv, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub use game_logic::master_source::formation::HEADER as HEADERS;
pub const MAX_ROWS: usize = 100_000;
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
mod grid;
pub(crate) use grid::grid_edit;
const MAX_POSITIONS: usize = 5;
const GRID: std::ops::RangeInclusive<u8> = 1..=9;
const KINDS: [&str; 5] = ["ATK", "DEF", "SPD", "SKILLRATE", "SKILLPOWER"];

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
            if protect_formulas
                && value
                    .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
                    .starts_with(['=', '+', '-', '@'])
            {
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

const SCOPES: [&str; 3] = ["BATTLE", "CB", "BOTH"];
const CONDITIONS: [&str; 5] = ["ALL", "SLASH", "PIERCE", "STRIKE", "RANGED"];

#[derive(Clone, Serialize, Deserialize)]
pub struct EditorEffect {
    enabled: bool,
    scope: String,
    condition_id: usize,
    attack_correction: i32,
    defense_correction: i32,
    speed_correction: i32,
    skill_activation_correction: i32,
    skill_power_correction: i32,
}
impl EditorEffect {
    pub(crate) fn board_summary(&self) -> Result<serde_json::Value> {
        self.validate()?;
        let mut labels = ["攻", "防", "速", "発動", "威力"]
            .into_iter()
            .zip(self.amounts())
            .filter(|(_, amount)| *amount != 0)
            .take(2)
            .map(|(label, amount)| {
                let direction = if amount < 0 { "DOWN" } else { "UP" };
                format!("{label}{direction}{}", amount.unsigned_abs())
            });
        let summary = match (labels.next(), labels.next()) {
            (Some(first), Some(second)) => format!("{first}  {second}"),
            (Some(first), None) => first,
            _ => return Ok(serde_json::json!({"effectless": true, "label": "効果なし"})),
        };
        Ok(serde_json::json!({"effectless": false, "label": summary}))
    }

    fn amounts(&self) -> [i32; 5] {
        [
            self.attack_correction,
            self.defense_correction,
            self.speed_correction,
            self.skill_activation_correction,
            self.skill_power_correction,
        ]
    }
    fn validate(&self) -> Result<()> {
        let amounts = self.amounts();
        if !SCOPES.contains(&self.scope.as_str())
            || self.condition_id >= CONDITIONS.len()
            || amounts.iter().any(|n| n.unsigned_abs() > 10)
        {
            return Err("Invalid formation effect values".into());
        }
        if !self.enabled
            && (self.scope != "BATTLE" || self.condition_id != 0 || amounts.iter().any(|n| *n != 0))
        {
            return Err("Disabled formation effect retains settings".into());
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<String> {
        self.validate()?;
        let segments = KINDS
            .iter()
            .zip(self.amounts())
            .filter(|(_, n)| *n != 0)
            .map(|(kind, n)| {
                format!(
                    "{kind}{}{}",
                    if n < 0 { "DOWN" } else { "UP" },
                    n.unsigned_abs()
                )
            })
            .collect::<Vec<_>>();
        if segments.is_empty() {
            return Ok("NONE".into());
        }
        Ok(format!(
            "{}_{}_{}",
            self.scope,
            CONDITIONS[self.condition_id],
            segments.join("|")
        ))
    }
}
fn decode_editor_effect(code: &str) -> Result<EditorEffect> {
    let mut values = [0; 5];
    let (enabled, scope, condition_id) = if code == "NONE" {
        (false, "BATTLE", 0)
    } else {
        normalize_effect(code)?;
        let parts: Vec<_> = code.split('_').collect();
        let condition = CONDITIONS
            .iter()
            .position(|c| *c == parts[1])
            .ok_or("Invalid effect condition")?;
        for token in parts[2].split('|') {
            let (index, tail) = KINDS
                .iter()
                .enumerate()
                .find_map(|(i, k)| token.strip_prefix(k).map(|tail| (i, tail)))
                .ok_or("Invalid effect")?;
            let (sign, digits) = if let Some(n) = tail.strip_prefix("UP") {
                (1, n)
            } else {
                (
                    -1,
                    tail.strip_prefix("DOWN")
                        .ok_or("Invalid effect direction")?,
                )
            };
            values[index] = sign * digits.parse::<i32>().map_err(|_| "Invalid effect amount")?;
        }
        (true, parts[0], condition)
    };
    Ok(EditorEffect {
        enabled,
        scope: scope.into(),
        condition_id,
        attack_correction: values[0],
        defense_correction: values[1],
        speed_correction: values[2],
        skill_activation_correction: values[3],
        skill_power_correction: values[4],
    })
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

pub fn editor_effect_amount(raw: &str, direction: &str) -> Result<i32> {
    let amount = raw
        .trim()
        .parse::<f64>()
        .map_err(|_| "Invalid effect amount")?;
    if !(0.0..=10.0).contains(&amount) || amount.fract() != 0.0 {
        return Err("Effect amount must be between 0 and 10".into());
    }
    match direction {
        "UP" | "DOWN" => editor_redirect_amount(amount as i32, direction),
        _ => Err("Invalid effect direction".into()),
    }
}

pub(crate) fn editor_redirect_amount(amount: i32, direction: &str) -> Result<i32> {
    if amount.unsigned_abs() > 10 {
        return Err("Effect amount must be between 0 and 10".into());
    }
    let magnitude = amount.abs();
    Ok(if direction == "DOWN" {
        -magnitude
    } else {
        magnitude
    })
}
