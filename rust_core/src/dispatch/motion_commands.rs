use super::{as_json, boolean, text, typed};
use crate::{animation::preview, motion, Result};
use serde_json::Value;

pub(super) fn handle(op: &str, v: &Value) -> Result<Value> {
    match op {
        "motion.preview_timeline" => preview::timeline(
            &v["sequence"],
            v["durations"].as_array().ok_or("Missing durations")?,
            v["anchors"].as_array().ok_or("Missing marker anchors")?,
        ),
        "motion.preview_new_marker" => preview::new_marker(
            &typed::<Vec<motion::PreviewInterval>>(&v["intervals"])?,
            typed(&v["tick"])?,
            text(v, "sequence_id")?,
            text(v, "id")?,
            text(v, "kind")?,
        ),
        "motion.preview_shift" => as_json(preview::shift_offsets(
            v["offsets"].as_array().ok_or("Missing offsets")?,
            typed(&v["delta"])?,
        )),
        "motion.preview_change" => crate::motion_edit::preview_change(
            &v["sequence"],
            &v["markers"],
            typed::<crate::motion_edit::Input>(&v["change"])?,
        ),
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
        "motion.preview_frame" => Ok(crate::animation::preview::frame(
            &typed::<Vec<motion::PreviewInterval>>(&v["intervals"])?,
            typed(&v["tick"])?,
            typed(&v["origin"])?,
            v["markers"].as_array().ok_or("Missing motion markers")?,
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
        _ => Err(format!("未対応操作: {op}")),
    }
}
