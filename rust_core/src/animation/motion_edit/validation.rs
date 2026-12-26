mod library;
mod sources;
mod timeline;

use crate::motion;
pub use library::validate_library;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn issue(code: &'static str, path: &str, msg: &str, warning: bool) -> motion::Issue {
    motion::Issue {
        code,
        message_ja: msg.into(),
        source_path: path.into(),
        recoverable: true,
        suggested_action: String::new(),
        level: if warning { "warning" } else { "error" },
    }
}

/// Asset observations are path -> actual SHA-256, null/missing means unavailable.
/// The host (phase 4) supplies this map from safe filesystem checks.
pub fn validate_project(
    p: &Value,
    observed: &BTreeMap<String, String>,
    export: bool,
) -> Vec<motion::Issue> {
    let mut out = vec![];
    if p["schema_version"].as_u64() != Some(1) || p["kind"] != "battle_motion_timing_project" {
        out.push(issue("SCHEMA_VERSION", "", "プロジェクト形式不正", false));
        return out;
    }
    if p["timebase"] != json!({"ticks_per_second":60}) {
        out.push(issue("TIMEBASE", "", "時間軸不正", false));
    }
    for k in ["assets", "stage_layout"] {
        if !p[k].is_object() {
            out.push(issue("DATA_SHAPE", k, "オブジェクト形式不正", false));
        }
    }
    for k in ["actors", "sequences", "markers"] {
        if !p[k].is_array() {
            out.push(issue("DATA_SHAPE", k, "配列形式不正", false));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let mut seen = BTreeSet::new();
    for k in ["actors", "sequences", "markers"] {
        if let Some(a) = p[k].as_array() {
            for x in a {
                if !x["id"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && seen.insert(s))
                {
                    out.push(issue("DUPLICATE_ID", k, "ID欠落または重複", false));
                }
            }
        }
    }
    sources::validate_assets(p, observed, &mut out);
    sources::validate_actors(p, &mut out);
    sources::validate_sequences(p, &mut out);
    let timeline = motion::resolve_timeline(p);
    timeline::validate_timeline(p, &timeline, export, &mut out);
    out.extend(timeline.issues);
    out
}
