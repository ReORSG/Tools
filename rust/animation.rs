use scene_logic::animation::frame_at;

pub fn raster_frames(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let integer = |key: &str| {
        request[key]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
    };
    let start = integer("start").ok_or("Invalid animation start frame")?;
    let count = integer("count")
        .filter(|count| (1..=12).contains(count))
        .ok_or("Invalid animation frame count")?;
    let end = start
        .checked_add(count)
        .filter(|end| *end <= 50_001)
        .ok_or("Invalid animation frame range")?;
    let duration = request["duration"]
        .as_u64()
        .ok_or("Invalid animation duration")?
        .min(u64::from(end)) as u32;
    let frames = (start..end)
        .map(|frame| {
            // A raster request names a frame explicitly and holds the final frame.
            // Treat the requested index as seconds at 1 fps to avoid float round-trips.
            frame_at(f64::from(frame), 1.0, duration, false).map_err(|error| format!("{error:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{frames:?}"))
}
