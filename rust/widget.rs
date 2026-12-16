use scene_logic::export::WidgetTiming;
use scene_logic::widget::{Keyframe, Node, PreviewKey, PreviewTrack, State, Track, pose};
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
    let parsed = tracks
        .iter()
        .map(raster_track)
        .collect::<Result<Vec<_>, _>>()?;
    let tracks = parsed
        .iter()
        .map(|(base, keys)| {
            PreviewTrack::new(keys)
                .map(|track| (*base, track))
                .map_err(|_| "Invalid Widget key order")
        })
        .collect::<Result<Vec<_>, _>>()?;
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
    let mut nodes = geometry
        .iter()
        .zip(&children)
        .zip(&tracks)
        .map(|((geometry, children), (base, _))| {
            let size = pair(geometry["size"][0].as_f64(), geometry["size"][1].as_f64())
                .ok_or("Invalid Widget size")?;
            let anchor = pair(
                geometry["anchor"][0].as_f64(),
                geometry["anchor"][1].as_f64(),
            )
            .ok_or("Invalid Widget anchor")?;
            Ok(Node {
                state: *base,
                track: Track::new(&[]).map_err(|_| "Invalid Widget track")?,
                size,
                anchor,
                // The caller applies the actual raster scale after resolving the image.
                sprite_size: size.iter().all(|side| *side > 0.0).then_some(size),
                loading_percent: None,
                children,
            })
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let output = frames
        .iter()
        .map(|frame| {
            let frame = frame.as_u64().ok_or("Invalid Widget frame")?;
            if tracks.is_empty() {
                return Ok("[]".to_owned());
            }
            for (node, (base, track)) in nodes.iter_mut().zip(&tracks) {
                node.state = raster_state(track.sample(*base, frame));
            }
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

fn raster_track(track: &Value) -> Result<(State, Vec<PreviewKey>), &'static str> {
    let options = &track["options"];
    if !options.is_object() {
        return Err("Invalid Widget options");
    }
    let value = |field: &str, default| options[field].as_f64().unwrap_or(default);
    let state = State {
        position: [value("x", 0.0), value("y", 0.0)],
        scale: [value("scaleX", 1.0), value("scaleY", 1.0)],
        rotation_degrees: value("rotation", 0.0),
        opacity: value("opacity", 255.0),
        visible: visibility(options).unwrap_or(true),
    };
    let keys = track["keyframes"].as_array().ok_or("Invalid Widget keys")?;
    let keys = keys
        .iter()
        .map(preview_key)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((state, keys))
}

fn preview_key(key: &Value) -> Result<PreviewKey, &'static str> {
    const FIELDS: [&str; 6] = [
        "positionx",
        "positiony",
        "scalex",
        "scaley",
        "rotation",
        "opacity",
    ];
    let [x, y, sx, sy, rotation, opacity] = FIELDS.map(|field| key[field].as_f64());
    let frame = key["frameid"].as_u64().ok_or("Invalid Widget key frame")?;
    Ok(PreviewKey {
        key: Keyframe {
            frame,
            position: [x, y],
            scale: [sx, sy],
            rotation_degrees: rotation,
            opacity,
            visible: visibility(key),
            linear: key["tweenType"].as_f64().unwrap_or_default() == 0.0,
        },
        use_base_if_invalid: FIELDS.map(|field| key.get(field).is_some()),
    })
}

fn visibility(record: &Value) -> Option<bool> {
    let value = record["visible"].as_str()?;
    Some(value != "0" && !value.eq_ignore_ascii_case("false"))
}

fn raster_state(mut state: State) -> State {
    state.opacity = state.opacity.clamp(0.0, 255.0);
    // The absolute area scale is |scale_x * scale_y|.
    state.visible &= (state.scale[0] * state.scale[1]).abs() >= 0.000001;
    state
}
