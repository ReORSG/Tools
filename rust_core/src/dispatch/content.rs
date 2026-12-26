use super::{as_json, boolean, text, typed};
use crate::{formation, gacha, Result};
use serde_json::{json, Value};

pub(super) fn handle(op: &str, v: &Value) -> Result<Value> {
    match op {
        "formation.editor_renumber" => formation::editor_renumber(
            typed(&v["formations"])?,
            v.get("selection")
                .filter(|x| !x.is_null())
                .map(typed)
                .transpose()?,
        ),
        "formation.editor_reorder" => {
            let mut rows: Vec<formation::EditorFormation> = typed(&v["formations"])?;
            let target = typed(&v["target"])?;
            formation::reorder(&mut rows, typed(&v["source"])?, target)?;
            formation::editor_renumber(rows, Some(target))
        }
        "formation.editor_grid" => as_json(formation::grid_edit(
            &typed::<Vec<u8>>(&v["grids"])?,
            typed(&v["grid"])?,
            typed(&v["action"])?,
        )?),
        "formation.editor_move" => formation::editor_move(
            typed(&v["formation"])?,
            typed(&v["source"])?,
            typed(&v["target"])?,
        ),
        "formation.editor_amount" => as_json(formation::editor_effect_amount(
            text(v, "raw")?,
            text(v, "direction")?,
        )?),
        "formation.editor_redirect_amount" => as_json(formation::editor_redirect_amount(
            typed(&v["amount"])?,
            text(v, "direction")?,
        )?),
        "formation.editor_effect" => {
            as_json(typed::<formation::EditorEffect>(&v["position"])?.encode()?)
        }
        "formation.editor_board" => typed::<Vec<formation::EditorEffect>>(&v["positions"])?
            .iter()
            .map(formation::EditorEffect::board_summary)
            .collect::<Result<Vec<_>>>()
            .map(Value::Array),
        "formation.editor_normalize" => as_json(formation::normalize_editor(
            typed(&v["formations"])?,
            boolean(v, "required", false)?,
        )?),
        "formation.editor_csv" => as_json(formation::editor_csv(
            typed(&v["formations"])?,
            boolean(v, "bom", true)?,
        )?),
        "formation.editor_import" => as_json(formation::editor_import(text(v, "csv")?)?),
        "formation.editor_text" => as_json(formation::formula_text(text(v, "text")?)),
        "formation.normalize" => Ok(
            json!({"csv":formation::normalize(text(v,"csv")?,boolean(v,"protect_formulas",true)?,boolean(v,"require_sequential_ids",true)?)?}),
        ),
        "gacha.master_ids" => as_json(gacha::master_ids(text(v, "csv")?.as_bytes())?),
        "gacha.editor_summary" => gacha::editor_summary(&v["table"]),
        "gacha.editor_change" => {
            let action: gacha::CandidateAction = typed(&v["action"])?;
            as_json(action.plan(typed(&v["length"])?, typed(&v["index"])?))
        }
        "gacha.editor_add" => gacha::editor_add(
            &v["table"],
            text(v, "rarity")?,
            &typed::<Vec<String>>(&v["values"])?,
            &typed(&v["valid_ids"])?,
        ),
        "gacha.editor_add_text" => gacha::editor_add_text(
            &v["table"],
            text(v, "rarity")?,
            text(v, "raw")?,
            &typed(&v["valid_ids"])?,
        ),
        "gacha.validate" => gacha::validate_table(&v["table"], &typed(&v["valid_ids"])?),
        "gacha.encode" => gacha::encode_table(&v["table"], &typed(&v["valid_ids"])?),
        "gacha.read" => crate::tool_catalog::read_gacha(
            v["content"].as_str().map(str::as_bytes),
            text(v, "kind")?,
            typed(&v["id"])?,
        ),
        _ => Err(format!("未対応操作: {op}")),
    }
}
