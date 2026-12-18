//! Native and JSON bridge entry point; no arbitrary file path/command invocation.
use crate::{
    character, effect_dictionary, formation, gacha, masters, motion, quest, quest_index,
    quest_random, resource, Result,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeSet;
fn typed<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or_else(|| format!("{k}は文字列です"))
}
fn boolean(v: &Value, k: &str, default: bool) -> Result<bool> {
    match v.get(k) {
        None => Ok(default),
        Some(x) => x.as_bool().ok_or_else(|| format!("{k}はboolです")),
    }
}
fn optional_ids(v: &Value, k: &str) -> Result<Option<BTreeSet<u32>>> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(ids) => Ok(Some(typed(ids)?)),
    }
}
fn as_json<T: serde::Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}
pub fn invoke(request: &Value) -> Result<Value> {
    let op = text(request, "operation")?;
    let v = request
        .get("input")
        .filter(|v| v.is_object())
        .ok_or("inputはオブジェクトです")?;
    match op {
        "formation.editor_renumber" => formation::editor_renumber(
            typed(&v["formations"])?,
            v.get("selection")
                .filter(|x| !x.is_null())
                .map(typed)
                .transpose()?,
        ),
        "formation.editor_move" => formation::editor_move(
            typed(&v["formation"])?,
            typed(&v["source"])?,
            typed(&v["target"])?,
        ),
        "formation.editor_amount" => as_json(formation::editor_effect_amount(
            text(v, "raw")?,
            text(v, "direction")?,
        )?),
        "formation.editor_effect" => {
            as_json(typed::<formation::EditorEffect>(&v["position"])?.encode()?)
        }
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
        "gacha.master_ids" => as_json(gacha::master_ids(text(v, "csv")?.as_bytes())?),
        "gacha.editor_summary" => gacha::editor_summary(&v["table"]),
        "gacha.editor_add" => gacha::editor_add(
            &v["table"],
            text(v, "rarity")?,
            &typed::<Vec<String>>(&v["values"])?,
            &typed(&v["valid_ids"])?,
        ),
        "gacha.validate" => gacha::validate_table(&v["table"], &typed(&v["valid_ids"])?),
        "gacha.encode" => gacha::encode_table(&v["table"], &typed(&v["valid_ids"])?),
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
        "effects.validate" => as_json(effect_dictionary::validate_rules(
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
        )?),
        "effects.extensions" => as_json(effect_dictionary::extensions(
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
        )?),
        "quest.editor_wave_keys" => as_json(quest::editor_wave_keys(&v["document"])),
        "quest.editor_wave_change" => quest::editor_wave_change(
            &v["document"],
            text(v, "selected")?,
            text(v, "action")?,
            v["mode"].as_str(),
        ),
        "quest.editor_status_references" => {
            as_json(quest::editor_status_references(&v["document"]))
        }
        "quest.editor_reward_count" => as_json(crate::canonical(
            text(v, "text")?.trim(),
            1,
            crate::MAX_SAFE_COUNT,
        )?),
        "quest.editor_status_value" => {
            quest::editor_status_value(text(v, "kind")?, text(v, "raw")?)
        }
        "quest.editor_percent" => quest::editor_percent(text(v, "raw")?),
        "quest.editor_drop_tsv" => quest::editor_drop_tsv(text(v, "text")?),
        "quest.editor_skill_id" => as_json(quest::public_skill_id(&v["value"]).ok()),
        "quest.editor_open" => quest::editor_open(text(v, "content")?.as_bytes()),
        "quest.editor_json_check" => quest::editor_json_check(text(v, "content")?.as_bytes()),
        "quest.editor_save" => {
            let raw = serde_json::to_vec(&v["document"]).map_err(|error| error.to_string())?;
            let document = &quest::parse(&raw)?;
            let findings = quest::validate(document);
            let content = if findings.is_empty() {
                quest::serialize(document)?
            } else {
                String::new()
            };
            Ok(json!({"json":content,"findings":findings}))
        }
        "quest.validate" => as_json(quest::validate(&v["document"])),
        "quest.references" => {
            let enemies = optional_ids(v, "enemy_ids")?;
            let skills = optional_ids(v, "skill_ids")?;
            let items = optional_ids(v, "item_ids")?;
            as_json(quest::references(
                &v["document"],
                enemies.as_ref(),
                skills.as_ref(),
                items.as_ref(),
            ))
        }
        "quest.index_reorder" => quest_index::reorder_output(quest_index::reorder(
            &typed::<Vec<quest_index::FileEntry>>(&v["entries"])?,
            &typed(&v["titles"])?,
            &typed::<Vec<String>>(&v["ordered_paths"])?,
            boolean(v, "locked", true)?,
        )?),
        "quest.serialize" => Ok(json!({"json":quest::serialize(&v["document"])?})),
        "quest.speed" => Ok(quest::speed_entries()),
        "quest.empty" => Ok(quest::empty_quest()),
        "quest.reward_capacity" => as_json(quest::reward_capacity(&v["document"])?),
        "quest.reorder" => as_json(quest::reorder_wave_keys(
            &typed::<Vec<String>>(&v["waves"])?,
            typed(&v["source_index"])?,
            typed(&v["insertion_index"])?,
        )?),
        "quest.reindex" => {
            quest::reindex_waves(&v["document"], &typed::<Vec<String>>(&v["order"])?)
        }
        "quest.drop_plan" | "quest.drop_apply" | "quest.editor_drop_batch" => {
            let plan = quest::plan_drop_rates(
                &v["document"],
                text(v, "scope")?,
                v["current_wave"].as_str().unwrap_or(""),
                v["item_text"].as_str().unwrap_or(""),
                text(v, "percent_text")?,
                boolean(v, "add_missing", false)?,
                v["count_text"].as_str().unwrap_or("1"),
            )?;
            if op == "quest.drop_plan" {
                as_json(plan)
            } else if op == "quest.editor_drop_batch" {
                if plan.changes.len() > 5000 {
                    return Err("Bulk Drop edit exceeds 5000 entries".into());
                }
                let mut result = json!({"changes":plan.changes,"total":plan.changes.len()});
                if boolean(v, "apply", false)? {
                    let document = quest::apply_drop_rates(&v["document"], &plan)?;
                    result["document"] = quest::parse(quest::serialize(&document)?.as_bytes())?;
                } else {
                    result["percentage"] = json!(crate::decimal::Decimal::from_value(&json!(
                        plan.probability
                    ))?
                    .shift(2)?
                    .plain()?);
                }
                Ok(result)
            } else {
                quest::apply_drop_rates(&v["document"], &plan)
            }
        }
        "quest.generate" => {
            let config = quest_random::prepare(
                &v["config"],
                &typed(&v["enemy_ids"])?,
                &typed(&v["skill_ids"])?,
                &typed(&v["item_ids"])?,
            )?;
            match v.get("index") {
                Some(index) => quest_random::generate(&config, typed(index)?),
                None => as_json(quest_random::generate_all(&config)?),
            }
        }
        "motion.preview_repair" => {
            crate::motion_edit::preview_repair(&v["sequence"], &v["markers"])
        }
        "motion.preview_layout" => crate::motion_edit::preview_layout(&v["parameters"]),
        "motion.preview_intervals" => as_json(motion::preview_intervals(
            &v["sequence"],
            &typed::<Vec<u64>>(&v["durations"])?,
        )?),
        "motion.preview_marker_tick" => as_json(motion::preview_marker_tick(
            &v["when"],
            &typed(&v["interval"])?,
        )),
        "motion.preview_position" => as_json(motion::preview_position(
            &typed::<Vec<motion::PreviewInterval>>(&v["intervals"])?,
            typed(&v["origin"])?,
            typed(&v["tick"])?,
        )),
        "motion.default_stage" => Ok(motion::default_stage_parameters()),
        "motion.position" => as_json(motion::stage_world_position(
            &v["stage_layout"],
            &v["actor"],
        )?),
        "motion.timeline" => as_json(motion::resolve_timeline(&v["project"])),
        "motion.effective_preset" => {
            motion::effective_preset(&v["project"], text(v, "key")?, v["character_id"].as_str())
        }
        "motion.relative_when" => {
            let timeline = motion::resolve_timeline(&v["project"]);
            as_json(motion::relative_when_for_tick(
                &timeline.intervals,
                typed(&v["tick"])?,
                v["actor_id"].as_str(),
            )?)
        }
        "motion.position_at_tick" => {
            let timeline = motion::resolve_timeline(&v["project"]);
            if !timeline.issues.is_empty() {
                return Err("タイムライン検証エラー".into());
            }
            as_json(motion::position_at_tick(
                &v["project"],
                text(v, "actor_id")?,
                typed(&v["tick"])?,
                &timeline.intervals,
            )?)
        }
        "resource.dictionary" => {
            resource::compile_dictionary(&typed::<Vec<resource::AssetMetadata>>(&v["files"])?)
        }
        "resource.dictionary_compact" => resource::compile_compact_dictionary(typed(&v["files"])?),
        "quest.empty_wave" => quest::empty_wave(text(v, "mode")?),
        "quest.wave_enemies" => Ok(quest::wave_enemies(&v["wave"])),
        "quest.occupied_slots" => as_json(quest::occupied_slots(&v["wave"])),
        "quest.integer_fields" => as_json(quest::integer_fields(&v["document"])),
        "quest.invalid_reward_counts" => as_json(quest::invalid_reward_counts(&v["document"])),
        "quest.index" => quest_index::index(
            &typed::<Vec<quest_index::FileEntry>>(&v["entries"])?,
            &typed(&v["titles"])?,
            &typed::<Vec<String>>(&v["unmanaged_files"])?,
            boolean(v, "locked", false)?,
        ),
        "quest.titles" => quest_index::titles(v["content"].as_str().map(str::as_bytes)),
        "quest.title_plan" => quest_index::title_plan(
            &typed::<Vec<quest_index::FileEntry>>(&v["entries"])?,
            &typed(&v["titles"])?,
            &typed::<Vec<String>>(&v["unmanaged_files"])?,
            boolean(v, "locked", false)?,
            typed(&v["id"])?,
            text(v, "title")?,
            text(v, "revision")?,
        ),
        "quest.preview" | "quest.create_plan" => quest_random::plan(
            &v["config"],
            &typed::<Vec<quest_index::FileEntry>>(&v["entries"])?,
            text(v, "revision")?,
            &typed(&v["enemy_ids"])?,
            &typed(&v["skill_ids"])?,
            &typed(&v["items"])?,
            if op == "quest.create_plan" {
                Some((
                    text(v, "expected_revision")?,
                    text(v, "expected_pool_revision")?,
                ))
            } else {
                None
            },
        ),
        "quest.presets_load" => {
            crate::quest_presets::load(v["content"].as_str().map(str::as_bytes))
        }
        "quest.presets_change" => {
            crate::quest_presets::change(v["content"].as_str().map(str::as_bytes), &v["request"])
        }
        "motion.summary" => {
            crate::motion_edit::summary(&v["project"], text(v, "key")?, text(v, "character_id")?)
        }
        "motion.new_project" => crate::motion_edit::new_project(typed(&v["new_ids"])?),
        "motion.edit" => crate::motion_edit::edit(
            &v["project"],
            text(v, "action")?,
            &v["parameters"],
            v.get("new_ids").map(typed).transpose()?.unwrap_or_default(),
        ),
        "motion.validate_library" => as_json(crate::motion_edit::validate_library(
            &v["project"],
            boolean(v, "for_export", false)?,
        )?),
        "motion.export_library" => crate::motion_edit::export_library(&v["project"]),
        "motion.validate_project" => as_json(crate::motion_edit::validate_project(
            &v["project"],
            &typed(&v["observed_hashes"])?,
            boolean(v, "for_export", false)?,
        )),
        "motion.export_project" => {
            crate::motion_edit::export_project(&v["project"], &typed(&v["observed_hashes"])?)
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
        "effects.load" => effect_dictionary::load(v["content"].as_str().map(str::as_bytes)),
        "effects.change" => effect_dictionary::change(
            v["content"].as_str().map(str::as_bytes),
            typed(&v["kind"])?,
            &typed::<Vec<effect_dictionary::Rule>>(&v["rules"])?,
            &v["expected_sha256"],
        ),
        "quest.enemy_catalog" => crate::tool_catalog::enemy_assets(
            &typed::<Vec<crate::tool_catalog::FileMetadata>>(&v["files"])?,
            boolean(v, "found", true)?,
        ),
        "quest.item_catalog" => crate::tool_catalog::item_master(
            v["csv"].as_str().map(str::as_bytes),
            v["selected_path"].as_str(),
        ),
        "gacha.read" => crate::tool_catalog::read_gacha(
            v["content"].as_str().map(str::as_bytes),
            text(v, "kind")?,
            typed(&v["id"])?,
        ),
        "public.gacha" => {
            let table = quest::parse(text(v, "content")?.as_bytes())?;
            gacha::validate_table(&table, &typed(&v["ids"])?)
        }
        "public.display" => {
            crate::public_data::validate_display(
                text(v, "content")?.as_bytes(),
                text(v, "kind")?,
                &typed(&v["ids"])?,
            )?;
            Ok(json!({"valid":true}))
        }
        "public.quest" => as_json(crate::public_data::publish_quest(
            text(v, "content")?.as_bytes(),
            typed(&v["id"])?,
            &typed(&v["skill_ids"])?,
            &typed(&v["item_ids"])?,
        )?),
        "public.manifest" => crate::public_data::manifest(typed(&v["files"])?),
        "public.collect" => as_json(crate::public_data::collect(
            &typed(&v["input_bytes"])?,
            &typed(&v["options"])?,
            &typed::<Vec<resource::AssetMetadata>>(&v["assets"])?,
            boolean(v, "routes_validated", false)?,
        )?),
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
        "draft.name" => as_json(crate::drafts::name(text(v, "tool")?, text(v, "path")?)?),
        "draft.load" => crate::drafts::load(
            text(v, "content")?.as_bytes(),
            text(v, "tool")?,
            text(v, "path")?,
        ),
        "draft.create" => crate::drafts::create(
            text(v, "tool")?,
            text(v, "path")?,
            &v["data"],
            v["source_sha256"].as_str(),
            text(v, "saved_at")?,
        ),
        "draft.remap_quest" => crate::drafts::remap_quest(
            text(v, "content")?.as_bytes(),
            text(v, "from")?,
            text(v, "to")?,
        ),
        "quest.route_classify" => as_json(crate::quest_routes::classify(typed(&v["id"])?)),
        "quest.route_classify_batch" => {
            crate::quest_routes::classify_batch(&typed::<Vec<u32>>(&v["ids"])?)
        }
        "quest.route_mapping" => crate::quest_routes::mapping(&v["rows"]),
        "quest.route_encode" => as_json(crate::quest_routes::encode(&v["rows"])?),
        "quest.route_parse" => crate::quest_routes::parse(text(v, "content")?.as_bytes()),
        "quest.route_import" => {
            crate::quest_routes::import_rows(text(v, "content")?, text(v, "format")?)
        }
        "quest.route_check_ids" => {
            crate::quest_routes::check_quest_ids(&v["mapping"], &typed(&v["quest_ids"])?)?;
            Ok(json!({"valid":true}))
        }
        "resource.preview" => resource::preview(
            &typed::<Vec<resource::AssetMetadata>>(&v["files"])?,
            &typed(&v["current_bytes"])?,
        ),
        "resource.confirm" => resource::confirm(
            &typed::<Vec<resource::AssetMetadata>>(&v["files"])?,
            &typed(&v["current_bytes"])?,
            &v["expected_sha256"],
        ),
        _ => Err(format!("未対応操作: {op}")),
    }
}
