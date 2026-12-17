use crate::path::invalid;
use serde_json::{Value, json};
use std::io::{self, Read};

const MAX_SOURCE_PIXELS: usize = 40_000_000;
const MAX_OUTPUT_PIXELS: usize = 16_777_216;
const CHANNELS: usize = 4;

type Size = [usize; 2];
type Crop = [usize; 4];
type Patch = (usize, Size, Size, Crop, bool);

fn byte_count([width, height]: Size, limit: usize) -> io::Result<usize> {
    width
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= limit)
        .map(|n| n * CHANNELS)
        .ok_or_else(|| invalid("Invalid raster dimensions"))
}

fn paint(
    output: &mut [u8],
    target: Size,
    source: &[u8],
    dimensions: Size,
    (origin_x, origin_y, crop, mirror): (usize, usize, Crop, bool),
    span: Size,
) -> io::Result<()> {
    let [left, top, right, bottom] = crop;
    let [width, height] = span;
    if left >= right
        || top >= bottom
        || right > dimensions[0]
        || bottom > dimensions[1]
        || origin_x > target[0]
        || width > target[0] - origin_x
        || origin_y > target[1]
        || height > target[1] - origin_y
    {
        return Err(invalid("Invalid raster patch"));
    }
    // Repeat the crop with source coordinates modulo its dimensions; mirror within the crop.
    for y in 0..height {
        let sy = top + y % (bottom - top);
        for x in 0..width {
            let offset = x % (right - left);
            let sx = if mirror {
                right - 1 - offset
            } else {
                left + offset
            };
            let src = (sy * dimensions[0] + sx) * CHANNELS;
            let dst = ((origin_y + y) * target[0] + origin_x + x) * CHANNELS;
            output[dst..dst + CHANNELS].copy_from_slice(&source[src..src + CHANNELS]);
        }
    }
    Ok(())
}

pub fn render(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let target: Size =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let sizes: Vec<Size> =
        serde_json::from_value(request["sources"].clone()).map_err(io::Error::other)?;
    let patches: Vec<Patch> =
        serde_json::from_value(request["patches"].clone()).map_err(io::Error::other)?;
    if sizes.len() > 9 || patches.len() > 9 {
        return Err(invalid("Too many raster patches"));
    }
    let mut output = vec![0; byte_count(target, MAX_OUTPUT_PIXELS)?];
    let mut sources = Vec::new();
    for &size in &sizes {
        let mut pixels = vec![0; byte_count(size, MAX_SOURCE_PIXELS)?];
        input.read_exact(&mut pixels)?;
        sources.push(pixels);
    }
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected raster input"));
    }
    for (role, [x, y], span, crop, mirror) in patches {
        let source = sources
            .get(role)
            .ok_or_else(|| invalid("Invalid raster source"))?;
        paint(
            &mut output,
            target,
            source,
            sizes[role],
            (x, y, crop, mirror),
            span,
        )?;
    }
    Ok((json!({"size":output.len()}), output))
}
