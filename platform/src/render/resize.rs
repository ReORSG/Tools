use crate::path::invalid;
use serde_json::{Value, json};
use std::io::{self, Read};

const MAX_PIXELS: usize = 40_000_000;
const PRECISION: u32 = 22;
const UNIT: i64 = 1 << PRECISION;

type Size = [usize; 2];

fn count([w, h]: Size) -> io::Result<usize> {
    w.checked_mul(h)
        .filter(|&n| n > 0 && n <= MAX_PIXELS)
        .map(|n| n * 4)
        .ok_or_else(|| invalid("Invalid resize dimensions"))
}

fn kernel(x: f64, cubic: bool) -> f64 {
    let x = x.abs();
    if !cubic {
        return (1. - x).max(0.);
    }
    // Catmull-Rom cubic convolution (a = -0.5).
    if x < 1. {
        ((1.5 * x - 2.5) * x) * x + 1.
    } else if x < 2. {
        (((-0.5 * x + 2.5) * x - 4.) * x) + 2.
    } else {
        0.
    }
}

fn weights(source: usize, target: usize, cubic: bool) -> Vec<(usize, Vec<i64>)> {
    let ratio = source as f64 / target as f64;
    let scale = ratio.max(1.);
    let support = scale * if cubic { 2. } else { 1. };
    (0..target)
        .map(|index| {
            // Filter at output pixel centers, widened for minification.
            let center = (index as f64 + 0.5) * ratio;
            let start = ((center - support + 0.5) as usize).min(source);
            let end = ((center + support + 0.5) as usize).min(source);
            let mut values: Vec<f64> = (start..end)
                .map(|i| kernel((i as f64 + 0.5 - center) / scale, cubic))
                .collect();
            let sum: f64 = values.iter().sum();
            for weight in &mut values {
                *weight /= sum;
            }
            (
                start,
                values
                    .into_iter()
                    .map(|w| (w * UNIT as f64).round() as i64)
                    .collect(),
            )
        })
        .collect()
}

fn resample(source: &[u8], size: Size, target: usize, axis: usize, cubic: bool) -> Vec<u8> {
    let width = size[0];
    let mut output_size = size;
    output_size[axis] = target;
    let mut result = vec![0; output_size[0] * output_size[1] * 4];
    let filters = weights(size[axis], target, cubic);
    for y in 0..output_size[1] {
        for x in 0..output_size[0] {
            let (start, weights) = &filters[if axis == 0 { x } else { y }];
            let mut values = [UNIT / 2; 4];
            for (index, &weight) in weights.iter().enumerate() {
                let offset = if axis == 0 {
                    (y * width + start + index) * 4
                } else {
                    ((start + index) * width + x) * 4
                };
                for channel in 0..4 {
                    values[channel] += i64::from(source[offset + channel]) * weight;
                }
            }
            let offset = (y * output_size[0] + x) * 4;
            for channel in 0..4 {
                result[offset + channel] = (values[channel] >> PRECISION).clamp(0, 255) as u8;
            }
        }
    }
    result
}

pub fn resize(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let source: Size =
        serde_json::from_value(request["source"].clone()).map_err(io::Error::other)?;
    let mut target: Size =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let cubic = request["cubic"].as_bool().unwrap_or(false);
    let mut pixels = vec![0; count(source)?];
    if request["thumbnail"].as_bool().unwrap_or(false) {
        target = thumbnail(source, target)?;
    }
    count(target)?;
    count([target[0], source[1]])?;
    input.read_exact(&mut pixels)?;
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected resize input"));
    }
    if source != target {
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            for value in &mut pixel[..3] {
                *value = ((u32::from(*value) * alpha + 127) / 255) as u8;
            }
        }
        if source[0] != target[0] {
            pixels = resample(&pixels, source, target[0], 0, cubic);
        }
        if source[1] != target[1] {
            pixels = resample(&pixels, [target[0], source[1]], target[1], 1, cubic);
        }
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            if alpha != 0 && alpha != 255 {
                // Convert premultiplied samples back to straight RGBA.
                for value in &mut pixel[..3] {
                    *value = (u32::from(*value) * 255 / alpha).min(255) as u8;
                }
            }
        }
    }
    Ok((
        json!({"size":pixels.len(),"width":target[0],"height":target[1]}),
        pixels,
    ))
}

fn thumbnail([w, h]: Size, [max_w, max_h]: Size) -> io::Result<Size> {
    if max_w == 0 || max_h == 0 {
        return Err(invalid("Invalid thumbnail dimensions"));
    }
    if w <= max_w && h <= max_h {
        return Ok([w, h]);
    }
    let aspect = w as f64 / h as f64;
    let round_aspect = |value: f64, err: &dyn Fn(f64) -> f64| {
        let floor = value.floor();
        let ceil = value.ceil();
        (if err(floor) <= err(ceil) { floor } else { ceil }).max(1.) as usize
    };
    // Choose the integer dimension whose aspect-ratio error is smallest.
    if max_w as f64 / max_h as f64 >= aspect {
        Ok([
            round_aspect(max_h as f64 * aspect, &|n| {
                (aspect - n / max_h as f64).abs()
            }),
            max_h,
        ])
    } else {
        Ok([
            max_w,
            round_aspect(max_w as f64 / aspect, &|n| {
                if n == 0. {
                    0.
                } else {
                    (aspect - max_w as f64 / n).abs()
                }
            }),
        ])
    }
}
