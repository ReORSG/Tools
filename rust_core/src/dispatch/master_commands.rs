use super::{as_json, boolean, optional_ids, text, typed};
use crate::{character, effect_dictionary, masters, Result};
use serde_json::{json, Value};

pub(super) fn handle(op: &str, v: &Value) -> Result<Value> {
    match op {
        "character.validate" | "character.encode" => {
            let skill = optional_ids(v, "skill_ids")?;
            let tactics = optional_ids(v, "tactics_ids")?;
            let refs = character::References {
                skill_ids: skill.as_ref(),
                tactics_ids: tactics.as_ref(),
                require_skill: boolean(v, "require_skill_reference", false)?,
                require_tactics: boolean(v, "require_tactics_reference", false)?,
            };
            if op == "character.validate" {
                as_json(character::validate_rows(&v["rows"], refs)?)
            } else {
                Ok(json!({"csv":character::encode_rows(&v["rows"],refs)?}))
            }
        }
        "character.parse" => character::parse_editable(text(v, "csv")?.as_bytes()),
        "character.statistics" => character::bp_statistics(&v["rows"]),
        "character.compose_id" => as_json(character::compose_id(
            typed(&v["variant"])?,
            typed(&v["flag"])?,
            typed(&v["base"])?,
        )?),
        "character.apply_id" => character::apply_id(
            &v["rows"],
            typed(&v["index"])?,
            typed(&v["variant"])?,
            typed(&v["flag"])?,
            typed(&v["base"])?,
        ),
        "character.preview_path" => as_json(character::preview_path(&v["record"])?),
        "character.collection_groups" => {
            as_json(character::collection_groups(&typed::<Vec<u32>>(&v["ids"])?))
        }
        "character.editor_id" => Ok(character::editor_id(v).map_or(
            Value::Null,
            |(variant, flag, base)| json!({"variant":variant,"flag":flag,"base":base}),
        )),
        "character.id_parts" => {
            let (variant, flag, base) = character::character_id(
                typed(&v["id"])?,
                v.get("bp")
                    .filter(|x| !x.is_null())
                    .map(typed)
                    .transpose()?,
            )?;
            Ok(json!({"variant":variant,"flag":flag,"base":base}))
        }
        "character.display_names" => Ok(character::display_names(
            &typed::<Vec<u32>>(&v["ids"])?,
            &v["collections"],
        )),
        "masters.reference_ids" => {
            as_json(masters::reference_ids(typed(&v["kind"])?, text(v, "csv")?)?)
        }
        "masters.parse" | "masters.validate" | "masters.encode" => {
            let kind: masters::Kind = typed(&v["kind"])?;
            let ext = if let Some(rules) = v.get("rules") {
                effect_dictionary::extensions(kind, &typed::<Vec<effect_dictionary::Rule>>(rules)?)?
            } else {
                masters::Extensions::default()
            };
            if op == "masters.parse" {
                as_json(masters::parse_csv(kind, text(v, "csv")?.as_bytes())?)
            } else {
                let rows: Vec<Vec<String>> = typed(&v["rows"])?;
                if op == "masters.validate" {
                    as_json(masters::validate_rows(kind, &rows, &ext)?)
                } else {
                    Ok(json!({"csv":masters::encode_rows(kind,&rows,&ext)?}))
                }
            }
        }
        "masters.metadata" => masters::metadata(
            typed(&v["kind"])?,
            &v.get("rules")
                .map(typed::<Vec<effect_dictionary::Rule>>)
                .transpose()?
                .unwrap_or_default(),
            v["revision"].as_str(),
        ),
        "masters.description" => crate::description::analyze(
            typed(&v["kind"])?,
            text(v, "description")?,
            &typed::<Vec<String>>(&v["row"])?,
            &v["schema"],
        ),
        "masters.description_batch" => as_json(crate::description::analyze_batch(
            typed(&v["kind"])?,
            &typed::<Vec<Vec<String>>>(&v["rows"])?,
            &v["schema"],
        )?),
        "masters.path" => Ok(
            json!({"default":crate::tool_catalog::default_master_path(text(v,"kind")?)?,"folders":crate::tool_catalog::browse_folders(text(v,"kind")?)?,"writable":crate::tool_catalog::writable_master_path(text(v,"kind")?,v["path"].as_str().unwrap_or(""))}),
        ),
        "effects.validate" => as_json(effect_dictionary::validate_rules(
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
        )?),
        "effects.extensions" => as_json(effect_dictionary::extensions(
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
        )?),
        "effects.load" => effect_dictionary::load(v["content"].as_str().map(str::as_bytes)),
        "effects.change" => effect_dictionary::change(
            v["content"].as_str().map(str::as_bytes),
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
            &v["expected_sha256"],
        ),
        _ => Err(format!("未対応操作: {op}")),
    }
}
