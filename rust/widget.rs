use scene_logic::widget::{Node, State, Track, pose};

pub fn matrices(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let pair = |x: Option<f64>, y: Option<f64>| Some([x?, y?]);
    let layout = pair(request["layout"][0].as_f64(), request["layout"][1].as_f64())
        .ok_or("Invalid Widget layout")?;
    let geometry = request["geometry"]
        .as_array()
        .ok_or("Invalid Widget geometry")?;
    let poses = request["poses"]
        .as_array()
        .filter(|poses| (1..=12).contains(&poses.len()))
        .ok_or("Invalid Widget pose batch")?;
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
    let output = poses
        .iter()
        .map(|states| {
            let states = states
                .as_array()
                .filter(|states| states.len() == geometry.len())
                .ok_or("Invalid Widget states")?;
            if states.is_empty() {
                return Ok("[]".to_owned());
            }
            let nodes = geometry
                .iter()
                .zip(&children)
                .zip(states)
                .map(|((geometry, children), state)| {
                    let size = pair(geometry["size"][0].as_f64(), geometry["size"][1].as_f64())
                        .ok_or("Invalid Widget size")?;
                    Ok(Node {
                        state: State {
                            position: pair(
                                state["position"][0].as_f64(),
                                state["position"][1].as_f64(),
                            )
                            .ok_or("Invalid Widget position")?,
                            scale: pair(state["scale"][0].as_f64(), state["scale"][1].as_f64())
                                .ok_or("Invalid Widget scale")?,
                            rotation_degrees: state["rotation"]
                                .as_f64()
                                .ok_or("Invalid Widget rotation")?,
                            opacity: state["opacity"].as_f64().ok_or("Invalid Widget opacity")?,
                            visible: state["visible"]
                                .as_bool()
                                .ok_or("Invalid Widget visibility")?,
                        },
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
