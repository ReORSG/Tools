use crate::path::invalid;
use serde_json::{Value, json};
use std::io::{self, Read};

const MAX_PIXELS: usize = 40_000_000;
type Size = [usize; 2];

fn count([w, h]: Size) -> io::Result<usize> {
    w.checked_mul(h)
        .filter(|&n| n > 0 && n <= MAX_PIXELS)
        .map(|n| n * 4)
        .ok_or_else(|| invalid("Invalid affine dimensions"))
}

fn pixel(source: &[u8], size: Size, x: i64, y: i64, channel: usize) -> f64 {
    let x = x.clamp(0, size[0] as i64 - 1) as usize;
    let y = y.clamp(0, size[1] as i64 - 1) as usize;
    f64::from(source[(y * size[0] + x) * 4 + channel])
}

fn cubic([a, b, c, d]: [f64; 4], t: f64) -> f64 {
    // Cubic convolution for affine interpolation in the previous Pillow renderer.
    b + t * ((c - a) + t * (2. * (a - b) + c - d + t * (-a + b - c + d)))
}

fn sample(source: &[u8], size: Size, x: f64, y: f64, method: u64) -> [u8; 4] {
    if !(x >= 0. && y >= 0. && x < size[0] as f64 && y < size[1] as f64) {
        return [0; 4];
    }
    if method == 0 {
        let offset = (y as usize * size[0] + x as usize) * 4;
        return source[offset..offset + 4].try_into().expect("RGBA pixel");
    }
    // Bilinear and cubic samples are centered at half-integer pixel positions.
    let x = x - 0.5;
    let y = y - 0.5;
    let ix = x.floor() as i64;
    let iy = y.floor() as i64;
    let fx = x - ix as f64;
    let fy = y - iy as f64;
    let mut output = [0; 4];
    for (channel, result) in output.iter_mut().enumerate() {
        let p = |dx, dy| pixel(source, size, ix + dx, iy + dy, channel);
        let value = if method == 2 {
            let top = p(0, 0) + (p(1, 0) - p(0, 0)) * fx;
            let bottom = p(0, 1) + (p(1, 1) - p(0, 1)) * fx;
            top + (bottom - top) * fy
        } else {
            let row = |dy| cubic([p(-1, dy), p(0, dy), p(1, dy), p(2, dy)], fx);
            cubic([row(-1), row(0), row(1), row(2)], fy)
        };
        *result = value.clamp(0., 255.) as u8;
    }
    let alpha = u32::from(output[3]);
    if alpha != 0 && alpha != 255 {
        for channel in &mut output[..3] {
            *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
        }
    }
    output
}

pub fn transform(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let source: Size =
        serde_json::from_value(request["source"].clone()).map_err(io::Error::other)?;
    let target: Size =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let [a, b, c, d, e, f]: [f64; 6] =
        serde_json::from_value(request["coefficients"].clone()).map_err(io::Error::other)?;
    let method = request["method"]
        .as_u64()
        .filter(|x| [0, 2, 3].contains(x))
        .ok_or_else(|| invalid("Unsupported affine resampling method"))?;
    let mut pixels = vec![0; count(source)?];
    let mut output = vec![0; count(target)?];
    input.read_exact(&mut pixels)?;
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected affine input"));
    }
    if method != 0 {
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
    }
    for y in 0..target[1] {
        for x in 0..target[0] {
            // Source position = inverse affine matrix times output pixel center.
            let (sx, sy) = if method == 0 && (b != 0. || d != 0.) {
                // The legacy nearest affine uses 16.16 fixed-point stepping for sheared transforms.
                let fixed = |v: f64| (v * 65536. + 0.5).floor();
                (
                    (fixed(a) * x as f64 + fixed(b) * y as f64 + fixed(c + 0.5 * a + 0.5 * b))
                        / 65536.,
                    (fixed(d) * x as f64 + fixed(e) * y as f64 + fixed(f + 0.5 * d + 0.5 * e))
                        / 65536.,
                )
            } else {
                (
                    a * (x as f64 + 0.5) + b * (y as f64 + 0.5) + c,
                    d * (x as f64 + 0.5) + e * (y as f64 + 0.5) + f,
                )
            };
            let p = sample(&pixels, source, sx, sy, method);
            let i = (y * target[0] + x) * 4;
            output[i..i + 4].copy_from_slice(&p);
        }
    }
    Ok((json!({"size":output.len()}), output))
}

pub fn screen_matrix(request: &Value, source: Size, viewport: Size) -> io::Result<[f64; 6]> {
    let [a, b, c, d, tx, ty]: [f64; 6] =
        serde_json::from_value(request["matrix"].clone()).map_err(io::Error::other)?;
    let [px, py]: [f64; 2] =
        serde_json::from_value(request["pivot"].clone()).map_err(io::Error::other)?;
    let [w, h] = source.map(|n| n as f64);
    let view = &request["view"];
    let scale = view["scale"]
        .as_f64()
        .ok_or_else(|| invalid("Invalid view scale"))?;
    let [cx, cy]: [f64; 2] =
        serde_json::from_value(view["camera"].clone()).map_err(io::Error::other)?;
    let flip_x = view["flip_x"].as_bool().unwrap_or(false);
    let flip_y = view["flip_y"].as_bool().unwrap_or(false);
    let direction = if view["flip_screen_y"].as_bool().unwrap_or(false) {
        1.
    } else {
        -1.
    };
    // Texture pixel to bone: offset by pivot and reverse the requested texture axes.
    let (sx, ox) = if flip_x {
        (-1., (1. - px) * w)
    } else {
        (1., -px * w)
    };
    let (sy, oy) = if flip_y {
        (1., -py * h)
    } else {
        (-1., (1. - py) * h)
    };
    // Screen = viewport center + view scale * (bone matrix * pixel - camera).
    let [x, y] = [a * ox + c * oy + tx, b * ox + d * oy + ty];
    Ok([
        scale * (a * sx),
        direction * scale * (b * sx),
        scale * (c * sy),
        direction * scale * (d * sy),
        viewport[0] as f64 / 2. + scale * (x - cx),
        viewport[1] as f64 / 2. + direction * scale * (y - cy),
    ])
}

pub fn sprite(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let source: Size =
        serde_json::from_value(request["source"].clone()).map_err(io::Error::other)?;
    let viewport: Size =
        serde_json::from_value(request["viewport"].clone()).map_err(io::Error::other)?;
    let [a, b, c, d, tx, ty]: [f64; 6] = if request["view"].is_object() {
        screen_matrix(request, source, viewport)?
    } else {
        serde_json::from_value(request["matrix"].clone()).map_err(io::Error::other)?
    };
    count(source)?;
    count(viewport)?;
    // Inverse of the 2x2 affine linear part is (d,-c,-b,a)/det, det=a*d-b*c.
    let det = a * d - b * c;
    if det.abs() < 1e-10 {
        return Ok((json!({"size":0}), vec![]));
    }
    let [w, h] = source.map(|v| v as f64);
    let polygon =
        [(0., 0.), (w, 0.), (w, h), (0., h)].map(|(x, y)| [a * x + c * y + tx, b * x + d * y + ty]);
    let min = |axis| {
        polygon
            .iter()
            .map(|p| p[axis])
            .fold(f64::INFINITY, f64::min)
    };
    let max = |axis| {
        polygon
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let [x0, y0] = [
        (min(0).floor() - 1.).max(0.) as usize,
        (min(1).floor() - 1.).max(0.) as usize,
    ];
    let [x1, y1] = [
        (max(0).ceil() + 1.).min(viewport[0] as f64) as usize,
        (max(1).ceil() + 1.).min(viewport[1] as f64) as usize,
    ];
    if x0 >= x1 || y0 >= y1 {
        return Ok((json!({"size":0}), vec![]));
    }
    let [aa, bb, dd, ee] = [d / det, -c / det, -b / det, a / det];
    let dimensions = [x1 - x0, y1 - y0];
    let coefficients = [
        aa,
        bb,
        -aa * tx - bb * ty + aa * x0 as f64 + bb * y0 as f64,
        dd,
        ee,
        -dd * tx - ee * ty + dd * x0 as f64 + ee * y0 as f64,
    ];
    let (_, pixels) = transform(
        &json!({"source":source,"dimensions":dimensions,"coefficients":coefficients,"method":request["method"]}),
        input,
    )?;
    Ok((
        json!({"size":pixels.len(),"origin":[x0,y0],"dimensions":dimensions,"polygon":polygon}),
        pixels,
    ))
}
