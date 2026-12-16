use scene_logic::export::WidgetTiming;
use scene_logic::widget::{Keyframe, Node, State, Track, pose};
use serde_json::Value;

pub fn timings(input: &str) -> Result<String, String> {
    let actions: Vec<(f64, u64)> = scene_logic::json::parse(input)?;
    let timing: Vec<_> = actions
        .into_iter()
        .map(|(unit, last)| {
            WidgetTiming::new(unit, last)
                .map(|timing| (timing.duration, timing.frames_per_second()))
        })
        .collect();
    serde_json::to_string(&timing).map_err(|error| error.to_string())
}

pub fn matrices(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let pair = |x: Option<f64>, y: Option<f64>| Some([x?, y?]);
    let layout = pair(request["layout"][0].as_f64(), request["layout"][1].as_f64())
        .ok_or("Invalid Widget layout")?;
    let geometry = request["geometry"]
        .as_array()
        .ok_or("Invalid Widget geometry")?;
    let frames = request["frames"]
        .as_array()
        .filter(|frames| (1..=12).contains(&frames.len()))
        .ok_or("Invalid Widget frame batch")?;
    let tracks = request["tracks"]
        .as_array()
        .filter(|tracks| tracks.len() == geometry.len())
        .ok_or("Invalid Widget tracks")?;
    let children = geometry
        .iter()
        .map(|node| {
            node["children"]
                .as_array()
                .ok_or("Invalid Widget children")?
                .iter()
                .map(|index| {
                    index
                        .as_u64()
                        .and_then(|index| usize::try_from(index).ok())
                        .ok_or("Invalid Widget child")
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let output = frames
        .iter()
        .map(|frame| {
            let frame = frame.as_u64().ok_or("Invalid Widget frame")?;
            if tracks.is_empty() {
                return Ok("[]".to_owned());
            }
            let nodes = geometry
                .iter()
                .zip(&children)
                .zip(tracks)
                .map(|((geometry, children), track)| {
                    let size = pair(geometry["size"][0].as_f64(), geometry["size"][1].as_f64())
                        .ok_or("Invalid Widget size")?;
                    Ok(Node {
                        state: sample(track, frame)?,
                        track: Track::new(&[]).map_err(|_| "Invalid Widget track")?,
                        size,
                        anchor: pair(
                            geometry["anchor"][0].as_f64(),
                            geometry["anchor"][1].as_f64(),
                        )
                        .ok_or("Invalid Widget anchor")?,
                        // The caller applies the actual raster scale after resolving the image.
                        sprite_size: size.iter().all(|side| *side > 0.0).then_some(size),
                        loading_percent: None,
                        children,
                    })
                })
                .collect::<Result<Vec<_>, &str>>()?;
            let evaluated = pose(&nodes, 0, layout, 0.0, 1.0, 1, false)
                .map_err(|error| format!("{error:?}"))?;
            let draws = evaluated
                .draw
                .into_iter()
                .map(|draw| {
                    if !draw
                        .matrix
                        .0
                        .into_iter()
                        .chain([draw.alpha])
                        .all(f64::is_finite)
                    {
                        return Err("Non-finite Widget matrix");
                    }
                    Ok(format!(
                        "[{},{:?},{}]",
                        draw.node, draw.matrix.0, draw.alpha
                    ))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("[{}]", draws.join(",")))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(format!("[{}]", output.join(",")))
}

fn sample(track: &Value, frame: u64) -> Result<State, &'static str> {
    let mut base = [0.0; 6];
    for (index, value) in base.iter_mut().enumerate() {
        *value = track["base"][index].as_f64().ok_or("Invalid Widget base")?;
    }
    let mut state = State {
        position: [base[0], base[1]],
        scale: [base[2], base[3]],
        rotation_degrees: base[4],
        opacity: base[5],
        visible: track["visible"]
            .as_bool()
            .ok_or("Invalid Widget visibility")?,
    };
    let keys = track["keys"].as_array().ok_or("Invalid Widget keys")?;
    if !keys.is_empty() {
        // ExportJson allows repeated frame IDs. Select the last key at the
        // current frame and the first key at the next distinct frame.
        let next = keys.partition_point(|key| key["frame"].as_u64().is_some_and(|id| id <= frame));
        let start = &keys[next.saturating_sub(1)];
        let start_frame = start["frame"].as_u64().ok_or("Invalid Widget key frame")?;
        let first = keyframe(start, start_frame, Some(base));
        state = match keys.get(next).filter(|_| next > 0) {
            Some(end) => {
                let end_frame = end["frame"].as_u64().ok_or("Invalid Widget key frame")?;
                Track::new(&[first, keyframe(end, end_frame, None)])
                    .map_err(|_| "Invalid Widget segment")?
                    .sample(state, frame)
            }
            None => Track::new(&[first])
                .map_err(|_| "Invalid Widget key")?
                .sample(state, frame),
        };
    }
    Ok(raster_state(state))
}

fn keyframe(key: &Value, frame: u64, base: Option<[f64; 6]>) -> Keyframe {
    let value = |index: usize| {
        key["values"][index].as_f64().or_else(|| {
            base.filter(|_| key["present"][index].as_bool() == Some(true))
                .map(|base| base[index])
        })
    };
    Keyframe {
        frame,
        position: [value(0), value(1)],
        scale: [value(2), value(3)],
        rotation_degrees: value(4),
        opacity: value(5),
        visible: key["visible"].as_bool(),
        linear: key["linear"].as_bool() == Some(true),
    }
}

fn raster_state(mut state: State) -> State {
    state.opacity = state.opacity.clamp(0.0, 255.0);
    // The absolute area scale is |scale_x * scale_y|.
    state.visible &= (state.scale[0] * state.scale[1]).abs() >= 0.000001;
    state
}
