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
