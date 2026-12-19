use super::super::schema::{allowed, find_index, EVENTS, MOTIONS};
use super::issue;
use crate::motion;
use serde_json::Value;
use std::collections::BTreeMap;

struct SequenceSpan {
    start: u64,
    end: u64,
    stages: usize,
}

pub(super) fn validate_timeline(
    p: &Value,
    timeline: &motion::Timeline,
    export: bool,
    out: &mut Vec<motion::Issue>,
) {
    let mut spans = BTreeMap::<&str, SequenceSpan>::new();
    if export || !timeline.resolved.is_empty() {
        for interval in &timeline.intervals {
            let span = spans.entry(&interval.sequence_id).or_insert(SequenceSpan {
                start: interval.start_tick,
                end: interval.end_tick,
                stages: 0,
            });
            // The authored range spans all stages, including any wait between them.
            span.start = span.start.min(interval.start_tick);
            span.end = span.end.max(interval.end_tick);
            span.stages += 1;
        }
    }
    validate_markers(p, timeline, &spans, export, out);
    if export {
        validate_approval(p, &spans, out);
    }
}

fn validate_markers(
    p: &Value,
    timeline: &motion::Timeline,
    spans: &BTreeMap<&str, SequenceSpan>,
    export: bool,
    out: &mut Vec<motion::Issue>,
) {
    for item in &timeline.resolved {
        let m = &item["marker"];
        let id = m["id"].as_str().unwrap_or("");
        let tick = item["tick"].as_u64().unwrap_or(0);
        if !allowed(&m["type"], EVENTS) {
            out.push(issue("EVENT_TYPE", id, "未対応Marker種類", false));
        }
        if !m["actor_id"].is_null()
            && m["actor_id"]
                .as_str()
                .is_none_or(|id| find_index(&p["actors"], id).is_err())
        {
            out.push(issue("MARKER_ACTOR", id, "Marker Actor参照不正", false));
        }
        if !allowed(
            &m["evidence_status"],
            &["unverified", "provisional", "observed", "adopted"],
        ) {
            out.push(issue("EVIDENCE_STATUS", id, "根拠状態不正", false));
        }
        if !spans.is_empty()
            && !spans
                .values()
                .any(|span| span.start <= tick && tick < span.end)
            && m["out_of_range_approved"] != true
        {
            out.push(issue(
                "MARKER_OUTSIDE",
                id,
                "MarkerはSequence範囲外",
                !export,
            ));
        }
        if export
            && m["type"] != "annotation"
            && (m["approved"] != true || !allowed(&m["evidence_status"], &["observed", "adopted"]))
        {
            out.push(issue("MARKER_UNAPPROVED", id, "Marker未承認", false));
        }
        if m["type"] == "reaction_motion" && !allowed(&m["settings"]["motion"], MOTIONS) {
            out.push(issue("REACTION_MOTION", id, "被弾Motion不正", false));
        }
        if export
            && allowed(&m["type"], &["voice_request", "se_request"])
            && !m["settings"]["voice_identifier"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 128)
        {
            out.push(issue(
                if m["type"] == "voice_request" {
                    "VOICE_IDENTIFIER"
                } else {
                    "SE_IDENTIFIER"
                },
                id,
                "Voice/SE識別子不正",
                false,
            ));
        }
    }
}

fn validate_approval(
    p: &Value,
    spans: &BTreeMap<&str, SequenceSpan>,
    out: &mut Vec<motion::Issue>,
) {
    let layout = &p["stage_layout"];
    if !allowed(&layout["status"], &["observed", "adopted"]) {
        out.push(issue("LAYOUT_UNVERIFIED", "", "Stage配置未確認", false));
    }
    let params = &layout["parameters"];
    if ![
        "ally_origin",
        "enemy_origin",
        "basis_x",
        "basis_y",
        "foot_anchor",
        "global_scale",
    ]
    .iter()
    .all(|k| params.get(*k).is_some())
    {
        out.push(issue("LAYOUT_PARAMS", "", "Stage配置パラメータ不足", false));
    } else if !params.as_object().is_some_and(|o| {
        o.values().all(|v| {
            if let Some(a) = v.as_array() {
                a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite))
            } else {
                v.as_f64().is_some_and(f64::is_finite)
            }
        })
    }) {
        out.push(issue("LAYOUT_FINITE", "", "Stage配置数値不正", false));
    }
    if let Some(s) = p["sequences"].as_array() {
        if s.is_empty() {
            out.push(issue("SEQUENCE_EMPTY", "", "Sequenceなし", false));
        }
        if s.iter().any(|x| x["approved"] != true) {
            out.push(issue("SEQUENCE_UNAPPROVED", "", "Sequence未承認", false));
        }
        if s.iter().any(|x| {
            let resolved = x["id"]
                .as_str()
                .and_then(|id| spans.get(id))
                .map_or(0, |span| span.stages);
            resolved != x["stages"].as_array().map_or(0, Vec::len)
        }) {
            out.push(issue("STAGES_INCOMPLETE", "", "Motion参照未解決", false));
        }
    }
}
