use super::{as_json, boolean, optional_ids, text, typed};
use crate::quests::{generator_input, slots};
use crate::{quest, quest_index, quest_random, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) fn handle(op: &str, v: &Value) -> Result<Value> {
    match op {
        "quest.editor_multi_rows" => Ok(slots::rows(
            typed(&v["selected"])?,
            &typed::<Vec<Value>>(&v["multi"])?,
            &typed::<Vec<_>>(&v["others"])?,
        )),
        "quest.editor_multi_toggle" => as_json(slots::toggle(
            typed(&v["multi"])?,
            typed(&v["slot"])?,
            typed(&v["checked"])?,
        )),
        "quest.editor_enemy_ids" => as_json(generator_input::enemy_ids(
            text(v, "text")?,
            v.get("toggle").map(typed).transpose()?,
        )?),
        "quest.editor_generator" => generator_input::config(v),
        "quest.editor_generator_action" => as_json(
            generator_input::Generation::deserialize(v)
                .map_err(|error| error.to_string())?
                .action()?,
        ),
        "quest.editor_rewards" => {
            let rewards = generator_input::rewards(&v["rows"])?;
            if let Some(ids) = v.get("item_ids") {
                let ids = typed::<BTreeSet<String>>(ids)?;
                if rewards
                    .iter()
                    .any(|row| !ids.contains(&row["item_id"].to_string()))
                {
                    return Err("Offline Item Masterに存在しないIDがあります。".into());
                }
            }
            as_json(rewards)
        }
        "quest.editor_wave_keys" => as_json(quest::editor_wave_keys(&v["document"])),
        "quest.editor_wave_view" => Ok(quest::editor_wave_view(
            &v["document"],
            v["selected"].as_str(),
        )),
        "quest.editor_missing_status_fields" => as_json(
            v["statuses"]
                .as_array()
                .ok_or("Missing Quest statuses")?
                .iter()
                .map(quest::editor_missing_status_fields)
                .collect::<Vec<_>>(),
        ),
        "quest.editor_status_index" => {
            let document = &v["document"];
            let count = |status| json!(quest::editor_missing_status_fields(status).len());
            let missing: serde_json::Map<_, _> = match &document["enemy_status"] {
                Value::Object(rows) => rows
                    .iter()
                    .map(|(id, status)| (id.clone(), count(status)))
                    .collect(),
                Value::Array(rows) => rows
                    .iter()
                    .enumerate()
                    .map(|(id, status)| (id.to_string(), count(status)))
                    .collect(),
                _ => serde_json::Map::new(),
            };
            Ok(json!({
                "references":quest::editor_status_references(document),
                "missing":missing,
            }))
        }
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
        "quest.editor_metadata_placements" => as_json(quest::metadata_placements(
            Vec::deserialize(&v["headers"]).map_err(|error| error.to_string())?,
        )),
        "quest.editor_metadata_values" => Ok(quest::metadata_values(
            Vec::deserialize(&v["fields"]).map_err(|error| error.to_string())?,
        )),
        "quest.editor_status_edit" => Ok(quest::status_edit(typed(&v["fields"])?)),
        "quest.editor_duplicate_skills" => {
            as_json(quest::duplicate_skills(&v["first"], &v["second"]))
        }
        "quest.editor_route_id" => as_json(crate::canonical(text(v, "text")?, 0, u32::MAX as u64)?),
        "quest.editor_route_row" => as_json(crate::quest_routes::editor_route_row(
            text(v, "key")?,
            text(v, "text")?,
            boolean(v, "button_exists", false)?,
            &typed::<Vec<_>>(&v["existing"])?,
            typed(&v["edited_index"])?,
            &typed(&v["quest_ids"])?,
        )?),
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
        "quest.serialize_text" => {
            let document = quest::parse(text(v, "content")?.as_bytes())?;
            Ok(json!({"json":quest::serialize(&document)?}))
        }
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
        "quest.enemy_catalog" => crate::tool_catalog::enemy_assets(
            &typed::<Vec<crate::tool_catalog::FileMetadata>>(&v["files"])?,
            boolean(v, "found", true)?,
        ),
        "quest.item_catalog" => crate::tool_catalog::item_master(
            v["csv"].as_str().map(str::as_bytes),
            v["selected_path"].as_str(),
        ),
        "quest.route_classify" => as_json(crate::quest_routes::classify(typed(&v["id"])?)),
        "quest.route_story_page" => {
            let file = text(v, "file")?;
            let page = crate::quest_routes::STORY_PAGES
                .into_iter()
                .find(|page| page.file == file)
                .ok_or("対象外のストーリー一覧です。")?;
            as_json(crate::quest_routes::parse_story_page(
                page,
                text(v, "content")?,
            )?)
        }
        "quest.route_classify_batch" => {
            crate::quest_routes::classify_batch(&typed::<Vec<u32>>(&v["ids"])?)
        }
        "quest.route_mapping" => crate::quest_routes::mapping(&v["rows"]),
        "quest.editor_route_status" => Ok(crate::quest_routes::editor_route_status(
            &typed::<Vec<_>>(&v["rows"])?,
            &typed(&v["buttons"])?,
            &typed(&v["quest_ids"])?,
        )),
        "quest.editor_route_import_additions" => {
            as_json(crate::quest_routes::editor_import_additions(
                typed(&v["existing"])?,
                typed(&v["imported"])?,
                &typed(&v["buttons"])?,
                &typed(&v["quest_ids"])?,
            )?)
        }
        "quest.route_encode" => as_json(crate::quest_routes::encode(&v["rows"])?),
        "quest.route_parse" => crate::quest_routes::parse(text(v, "content")?.as_bytes()),
        "quest.route_import" => {
            crate::quest_routes::import_rows(text(v, "content")?, text(v, "format")?)
        }
        "quest.route_check_ids" => {
            crate::quest_routes::check_quest_ids(&v["mapping"], &typed(&v["quest_ids"])?)?;
            Ok(json!({"valid":true}))
        }
        _ => Err(format!("未対応操作: {op}")),
    }
}
