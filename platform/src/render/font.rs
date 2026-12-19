use crate::path::invalid;
use freetype::{Library, face::LoadFlag};
use serde_json::{Value, json};
use std::io::{self, Read};
use unicode_script::{Script, UnicodeScript};

const MAX_FONT_BYTES: usize = 32 * 1024 * 1024;
const MAX_PIXELS: usize = 16_777_216;
const MAX_SIDE: usize = 8192;

struct Glyph {
    id: u32,
    x: f64,
    y: f64,
}
struct Line {
    glyphs: Vec<Glyph>,
    width: f64,
}
struct Layout {
    glyphs: Vec<Glyph>,
    bounds: [f64; 4],
}

fn script_runs(text: &str) -> Vec<&str> {
    let mut start = 0;
    let mut current = None;
    let mut runs = Vec::new();
    for (index, ch) in text.char_indices() {
        let script = ch.script();
        if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
            continue;
        }
        if current.is_some_and(|previous| previous != script) {
            runs.push(&text[start..index]);
            start = index;
        }
        current = Some(script);
    }
    if start < text.len() {
        runs.push(&text[start..]);
    }
    runs
}

fn shape(font: &rustybuzz::Face<'_>, text: &str, size: u32) -> Line {
    let bidi = unicode_bidi::BidiInfo::new(text, None);
    // HarfBuzz font units convert to pixels by font_size / units_per_em.
    let scale = f64::from(size) / f64::from(font.units_per_em());
    let (mut x, mut y) = (0., 0.);
    let mut glyphs = Vec::new();
    for paragraph in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let rtl = levels[run.start].is_rtl();
            let mut scripts = script_runs(&text[run]);
            if rtl {
                scripts.reverse();
            }
            for script in scripts {
                let mut buffer = rustybuzz::UnicodeBuffer::new();
                buffer.push_str(script);
                buffer.set_direction(if rtl {
                    rustybuzz::Direction::RightToLeft
                } else {
                    rustybuzz::Direction::LeftToRight
                });
                buffer.guess_segment_properties();
                let shaped = rustybuzz::shape(font, &[], buffer);
                for (info, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                    glyphs.push(Glyph {
                        id: info.glyph_id,
                        x: x + f64::from(position.x_offset) * scale,
                        y: y - f64::from(position.y_offset) * scale,
                    });
                    x += f64::from(position.x_advance) * scale;
                    y -= f64::from(position.y_advance) * scale;
                }
            }
        }
    }
    Line { glyphs, width: x }
}

fn load_glyph(face: &freetype::Face, glyph: &Glyph) -> io::Result<()> {
    // Keep the fractional pen position at FreeType's 1/64-pixel precision.
    let mut matrix = freetype::Matrix {
        xx: 0x10000,
        xy: 0,
        yx: 0,
        yy: 0x10000,
    };
    let mut delta = freetype::Vector {
        x: ((glyph.x - glyph.x.floor()) * 64.).round() as _,
        y: (-(glyph.y - glyph.y.floor()) * 64.).round() as _,
    };
    face.set_transform(&mut matrix, &mut delta);
    face.load_glyph(glyph.id, LoadFlag::RENDER)
        .map_err(io::Error::other)
}

fn glyph_rect(face: &freetype::Face, glyph: &Glyph) -> [f64; 4] {
    let slot = face.glyph();
    let bitmap = slot.bitmap();
    let x = glyph.x.floor() + f64::from(slot.bitmap_left());
    let y = glyph.y.floor() - f64::from(slot.bitmap_top());
    [
        x,
        y,
        x + f64::from(bitmap.width()),
        y + f64::from(bitmap.rows()),
    ]
}

fn layout(
    face: &freetype::Face,
    font: &rustybuzz::Face<'_>,
    text: &str,
    size: u32,
    spacing: u32,
    center: bool,
) -> io::Result<Layout> {
    let metrics = face
        .size_metrics()
        .ok_or_else(|| invalid("Font size metrics unavailable"))?;
    let ascent = (metrics.ascender as f64 / 64.).ceil();
    let a = shape(font, "A", size);
    let mut line_height = ascent;
    for mut glyph in a.glyphs {
        glyph.y += ascent;
        load_glyph(face, &glyph)?;
        line_height = line_height.max(glyph_rect(face, &glyph)[3]);
    }
    let line_height = line_height + f64::from(spacing);
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| shape(font, line, size))
        .collect();
    let width = lines.iter().map(|line| line.width).fold(0., f64::max);
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut glyphs = Vec::new();
    for (index, line) in lines.into_iter().enumerate() {
        let x = if center {
            (width - line.width) / 2.
        } else {
            0.
        };
        let baseline = ascent + index as f64 * line_height;
        // Include the advance and baseline even for whitespace-only lines.
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(baseline);
        bounds[2] = bounds[2].max(x + line.width);
        bounds[3] = bounds[3].max(baseline);
        for mut glyph in line.glyphs {
            glyph.x += x;
            glyph.y += baseline;
            load_glyph(face, &glyph)?;
            let rect = glyph_rect(face, &glyph);
            bounds[0] = bounds[0].min(rect[0]);
            bounds[1] = bounds[1].min(rect[1]);
            bounds[2] = bounds[2].max(rect[2]);
            bounds[3] = bounds[3].max(rect[3]);
            glyphs.push(glyph);
        }
    }
    Ok(Layout { glyphs, bounds })
}

fn draw(
    face: &freetype::Face,
    layout: Layout,
    [width, height]: [usize; 2],
    origin: [f64; 2],
    color: [u8; 4],
) -> io::Result<Vec<u8>> {
    let count = width
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= MAX_PIXELS && width <= MAX_SIDE && height <= MAX_SIDE)
        .ok_or_else(|| invalid("Text raster exceeds limit"))?;
    let mut pixels = vec![0; count * 4];
    for mut glyph in layout.glyphs {
        glyph.x += origin[0];
        glyph.y += origin[1];
        load_glyph(face, &glyph)?;
        let [left, top, _, _] = glyph_rect(face, &glyph);
        let bitmap = face.glyph().bitmap();
        let mode = bitmap.pixel_mode().map_err(io::Error::other)?;
        if bitmap.width() == 0 || bitmap.rows() == 0 {
            continue;
        }
        let pitch = bitmap.pitch();
        let stride = pitch.unsigned_abs() as usize;
        let rows = bitmap.rows() as usize;
        for y in 0..rows {
            let dy = top as i64 + y as i64;
            if dy < 0 || dy >= height as i64 {
                continue;
            }
            let row = if pitch < 0 { rows - 1 - y } else { y };
            for x in 0..bitmap.width() as usize {
                let dx = left as i64 + x as i64;
                if dx < 0 || dx >= width as i64 {
                    continue;
                }
                use freetype::bitmap::PixelMode;
                let (column, shift, mask) = match mode {
                    PixelMode::Gray => (x, 0, 255),
                    PixelMode::Mono => (x / 8, 7 - x % 8, 1),
                    PixelMode::Gray2 => (x / 4, 6 - 2 * (x % 4), 3),
                    PixelMode::Gray4 => (x / 2, 4 - 4 * (x % 2), 15),
                    _ => return Err(invalid("Unsupported glyph bitmap format")),
                };
                let byte = *bitmap
                    .buffer()
                    .get(row * stride + column)
                    .ok_or_else(|| invalid("Invalid glyph bitmap stride"))?;
                let coverage = u32::from((byte >> shift) & mask) * 255 / u32::from(mask);
                if coverage == 0 {
                    continue;
                }
                // Coverage multiplies authored alpha; overlapping glyphs use source-over.
                let alpha = (coverage * u32::from(color[3]) + 127) / 255;
                let offset = (dy as usize * width + dx as usize) * 4;
                let previous = u32::from(pixels[offset + 3]);
                pixels[offset..offset + 3].copy_from_slice(&color[..3]);
                pixels[offset + 3] = (alpha + (previous * (255 - alpha) + 127) / 255) as u8;
            }
        }
    }
    Ok(pixels)
}

pub fn render(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let text = crate::text(request, "text")?;
    if text.chars().count() > 2048 || text.split('\n').count() > 32 {
        return Err(invalid("Text exceeds limit"));
    }
    let size = u32::try_from(crate::number(request, "font_size")?).map_err(io::Error::other)?;
    if !(1..=512).contains(&size) {
        return Err(invalid("Invalid font size"));
    }
    let index = u32::try_from(crate::number(request, "face")?).map_err(io::Error::other)?;
    let spacing = u32::try_from(crate::number(request, "spacing")?).map_err(io::Error::other)?;
    if spacing > 512 {
        return Err(invalid("Invalid text spacing"));
    }
    let mut bytes = Vec::new();
    input
        .take(MAX_FONT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > MAX_FONT_BYTES {
        return Err(invalid("Invalid font bytes"));
    }
    let library = Library::init().map_err(io::Error::other)?;
    let face = library
        .new_memory_face(bytes.clone(), index as isize)
        .map_err(io::Error::other)?;
    face.set_pixel_sizes(0, size).map_err(io::Error::other)?;
    let font = rustybuzz::Face::from_slice(&bytes, index)
        .ok_or_else(|| invalid("Invalid font shaping face"))?;
    let layout = layout(
        &face,
        &font,
        text,
        size,
        spacing,
        request["center"].as_bool().unwrap_or(true),
    )?;
    let bounds = layout.bounds;
    if request["dimensions"].is_null() {
        return Ok((json!({"size":0,"bounds":bounds}), vec![]));
    }
    let dimensions =
        serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)?;
    let origin = serde_json::from_value(request["origin"].clone()).map_err(io::Error::other)?;
    let color = serde_json::from_value(request["color"].clone()).map_err(io::Error::other)?;
    let pixels = draw(&face, layout, dimensions, origin, color)?;
    Ok((json!({"size":pixels.len(),"bounds":bounds}), pixels))
}
