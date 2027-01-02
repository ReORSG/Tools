use super::{as_json, boolean, text, typed};
use crate::{Result, gacha, quest, resource};
use serde_json::{Value, json};

pub(super) fn handle(op: &str, v: &Value) -> Result<Value> {
    match op {
        "resource.dictionary" => {
            resource::compile_dictionary(&typed::<Vec<resource::AssetMetadata>>(&v["files"])?)
        }
        "resource.dictionary_compact" => resource::compile_compact_dictionary(typed(&v["files"])?),
        "resource.preview" => resource::preview(
            &typed::<Vec<resource::AssetMetadata>>(&v["files"])?,
            &typed(&v["current_bytes"])?,
        ),
        "resource.confirm" => resource::confirm(
            &typed::<Vec<resource::AssetMetadata>>(&v["files"])?,
            &typed(&v["current_bytes"])?,
            &v["expected_sha256"],
        ),
        "public.gacha" => {
            let table = quest::parse(text(v, "content")?.as_bytes())?;
            gacha::validate_schedule(&table, 0)?;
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
        _ => Err(format!("未対応操作: {op}")),
    }
}
