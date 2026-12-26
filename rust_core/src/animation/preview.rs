use super::motion::{preview_position, PreviewInterval};
use serde_json::{json, Value};

pub(crate) fn frame(
    intervals: &[PreviewInterval],
    tick: u64,
    origin: [f64; 2],
    markers: &[Value],
) -> Value {
    let stage = intervals
        .iter()
        .find(|s| s.start <= tick && tick < s.end)
        .or_else(|| intervals.iter().rev().find(|s| s.end <= tick))
        .or_else(|| intervals.first());
    // Local frame = clamp(tick - start, 0, duration - 1), including gaps after a stage.
    let attacker=stage.map(|s| json!({"motion":s.motion,"start":s.start,"frame":tick.saturating_sub(s.start).min(s.duration.saturating_sub(1))}));
    let mut reaction = None;
    let mut active = Vec::new();
    let mut nearby = Vec::new();
    for (i, m) in markers.iter().enumerate() {
        let Some(at) = m[0].as_u64() else { continue };
        if at == tick {
            active.push(i);
        }
        if at.abs_diff(tick) <= 2 {
            nearby.push(i);
        }
        // The previous stable descending sort preferred the first marker on equal ticks.
        if m[1] == "reaction_motion"
            && m[2] == "defender"
            && at <= tick
            && reaction.is_none_or(|(previous, _)| at > previous)
        {
            reaction = Some((
                at,
                m[3].as_str().filter(|s| !s.is_empty()).unwrap_or("damage"),
            ));
        }
    }
    let (start, motion) = reaction.unwrap_or((0, "wait"));
    // Reaction frame = current tick - last applicable marker tick.
    json!({"attacker":attacker,"reaction":{"motion":motion,"frame":tick-start},
        "position":preview_position(intervals,origin,tick),"nearby":nearby,"active":active})
}

/// Editor duration fallback applies only to missing or non-integral metadata.
/// Valid nonpositive durations are raised to one tick by preview_intervals.
pub(crate) fn timeline(
    sequence: &Value,
    durations: &[Value],
    anchors: &[Value],
) -> crate::Result<Value> {
    const DEFAULT_DURATION: u64 = 24;
    let durations: Vec<_> = durations
        .iter()
        .map(|duration| {
            duration
                .as_i64()
                .filter(|d| d.unsigned_abs() <= crate::MAX_SAFE_COUNT)
                .map_or(DEFAULT_DURATION, |d| d.max(0) as u64)
        })
        .collect();
    let spans = super::motion::preview_intervals(sequence, &durations)?;
    let mut by_id = std::collections::BTreeMap::new();
    for span in &spans {
        // Like the original editor, use the first stage if draft IDs collide.
        by_id.entry(span.stage_id.as_str()).or_insert(span);
    }
    let ticks: Vec<_> = anchors
        .iter()
        .map(|when| {
            when["stage_id"]
                .as_str()
                .and_then(|id| by_id.get(id))
                .map_or(0, |span| super::motion::preview_marker_tick(when, span))
        })
        .collect();
    let end = spans.last().map_or(1, |s| s.next);
    Ok(json!({"intervals":spans,"end":end,"ticks":ticks}))
}

pub(crate) fn new_marker(
    intervals: &[PreviewInterval],
    tick: u64,
    sequence_id: &str,
    id: &str,
    kind: &str,
) -> crate::Result<Value> {
    let stage = intervals
        .iter()
        .find(|span| span.start <= tick && tick < span.next)
        .or_else(|| intervals.first())
        .ok_or("Missing motion stage")?;
    let settings = match kind {
        "voice_request" | "se_request" => json!({"voice_identifier":""}),
        "reaction_motion" => json!({"motion":"damage"}),
        _ => json!({}),
    };
    // Signed offset = current tick - stage start, including ticks before the first stage.
    let offset = i64::try_from(tick)
        .and_then(|tick| i64::try_from(stage.start).map(|start| tick - start))
        .map_err(|_| "Invalid marker tick")?;
    Ok(json!({
        "id":id,"type":kind,"label":kind,"target_role":"attacker","track":kind,
        "when":{"anchor":"stage_start","sequence_id":sequence_id,"stage_id":stage.stage_id,
                "stage_index":stage.index,"offset_ticks":offset},
        "evidence_status":"unverified","approved":false,"note":"","settings":settings
    }))
}

pub(crate) fn shift_offsets(offsets: &[Value], delta: i64) -> Vec<f64> {
    offsets
        .iter()
        .map(|offset| {
            let previous = offset
                .as_i64()
                .filter(|n| n.unsigned_abs() <= crate::MAX_SAFE_COUNT)
                .unwrap_or_default();
            // Offset after the gesture = original safe integer + pointer displacement in ticks.
            previous as f64 + delta as f64
        })
        .collect()
}
