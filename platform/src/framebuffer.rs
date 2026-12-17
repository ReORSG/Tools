use crate::path::invalid;
use serde_json::{Value, json};
use std::io::{self, Read};

const MAX_PIXELS: usize = 12_000_000;

pub fn readback(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let [width, height]: [usize; 2] =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let count = width
        .checked_mul(height)
        .filter(|&count| count > 0 && count <= MAX_PIXELS)
        .ok_or_else(|| invalid("Invalid GPU framebuffer dimensions"))?;
    let mut pixels = vec![0; count * 4];
    input.read_exact(&mut pixels)?;
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected framebuffer input"));
    }
    let stride = width * 4;
    for row in 0..height / 2 {
        let opposite = height - 1 - row;
        let (first, second) = pixels.split_at_mut(opposite * stride);
        first[row * stride..(row + 1) * stride].swap_with_slice(&mut second[..stride]);
    }
    if request["transparent"].as_bool().unwrap_or(false) {
        straight_alpha(&mut pixels);
    }
    Ok((json!({"size":pixels.len()}), pixels))
}

pub fn straight_alpha(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            // Straight RGB = round(premultiplied RGB * 255 / alpha).
            *channel = if alpha == 0 {
                0
            } else {
                ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8
            };
        }
    }
}
