use crate::path::invalid;
use serde_json::{Value, json};
use std::io::{self, Read};

const MAX_PIXELS: u64 = 16_777_216;

fn count([width, height]: [u32; 2]) -> io::Result<usize> {
    let size = u64::from(width) * u64::from(height);
    if size == 0 || size > MAX_PIXELS {
        return Err(invalid("Invalid blend dimensions"));
    }
    Ok(size as usize * 4)
}

fn factor(code: u32, channel: usize, source: [u8; 4], destination: [u8; 4]) -> io::Result<u32> {
    Ok(u32::from(match code {
        0 => 0,
        1 => 255,
        768 => source[channel],
        769 => 255 - source[channel],
        770 => source[3],
        771 => 255 - source[3],
        772 => destination[3],
        773 => 255 - destination[3],
        774 => destination[channel],
        775 => 255 - destination[channel],
        776 if channel == 3 => 255,
        776 => source[3].min(255 - destination[3]),
        _ => return Err(invalid("Unsupported blend factor")),
    }))
}

fn div255(value: u32) -> u32 {
    ((value >> 8) + value) >> 8
}

fn source_over(destination: [u8; 4], source: [u8; 4]) -> [u8; 4] {
    if source[3] == 0 {
        return destination;
    }
    // Straight-alpha source-over; use seven extra coefficient bits for Pillow-compatible rounding.
    let da = u32::from(destination[3]);
    let sa = u32::from(source[3]);
    let blend = da * (255 - sa);
    let alpha = sa * 255 + blend;
    let sc = (sa * 255 * 255 * 128) / alpha;
    let dc = 255 * 128 - sc;
    let mut result = [0; 4];
    for i in 0..3 {
        result[i] =
            (div255(u32::from(source[i]) * sc + u32::from(destination[i]) * dc + (128 << 7)) >> 7)
                as u8;
    }
    result[3] = div255(alpha + 128) as u8;
    result
}

fn blend_pixel(destination: [u8; 4], mut source: [u8; 4], blend: [u32; 2]) -> io::Result<[u8; 4]> {
    if blend == [770, 771] || blend == [1, 771] {
        return Ok(source_over(destination, source));
    }
    if blend[0] == 1 {
        let alpha = u32::from(source[3]);
        for channel in &mut source[..3] {
            *channel = (u32::from(*channel) * alpha / 255) as u8;
        }
    }
    let mut result = [0; 4];
    for channel in 0..4 {
        // GL_FUNC_ADD with 8-bit multiply truncation and saturating addition.
        let s = u32::from(source[channel]) * factor(blend[0], channel, source, destination)? / 255;
        let d =
            u32::from(destination[channel]) * factor(blend[1], channel, source, destination)? / 255;
        result[channel] = (s + d).min(255) as u8;
    }
    Ok(result)
}

pub fn blend(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let dimensions =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let size = count(dimensions)?;
    let pair: [u32; 2] =
        serde_json::from_value(request["blend"].clone()).map_err(io::Error::other)?;
    let tint: [u8; 4] =
        serde_json::from_value(request["tint"].clone()).map_err(io::Error::other)?;
    let mut destination = vec![0; size];
    let mut source = vec![0; size];
    input.read_exact(&mut destination)?;
    input.read_exact(&mut source)?;
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected blend input"));
    }
    for (dst, src) in destination.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
        let mut colored = [0; 4];
        for i in 0..4 {
            colored[i] = ((u32::from(src[i]) * u32::from(tint[i]) + 127) / 255) as u8;
        }
        let result = blend_pixel(dst.try_into().expect("RGBA pixel"), colored, pair)?;
        dst.copy_from_slice(&result);
    }
    Ok((json!({"size":destination.len()}), destination))
}
