use crate::path::invalid;
use image::{ExtendedColorType, ImageEncoder, ImageReader, codecs::png::PngEncoder};
use serde_json::{Value, json};
use std::io::{self, Cursor, Read};

const MAX_PIXELS: usize = 40_000_000;
const MAX_BYTES: usize = MAX_PIXELS * 4;

fn dimensions(request: &Value) -> io::Result<[u32; 2]> {
    serde_json::from_value(request["dimensions"].clone()).map_err(io::Error::other)
}

fn count([width, height]: [u32; 2]) -> io::Result<usize> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS as u64 {
        return Err(invalid("Invalid image dimensions"));
    }
    Ok(pixels as usize * 4)
}

pub fn decode(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let mut content = Vec::new();
    input.take(MAX_BYTES as u64 + 1).read_to_end(&mut content)?;
    if content.len() > MAX_BYTES {
        return Err(invalid("Encoded image exceeds limit"));
    }
    let reader = ImageReader::new(Cursor::new(&content)).with_guessed_format()?;
    let format = reader
        .format()
        .ok_or_else(|| invalid("Unknown image format"))?;
    if request["particle"].as_bool().unwrap_or(false)
        && !matches!(format, image::ImageFormat::Png | image::ImageFormat::Tiff)
    {
        return Err(invalid("Unsupported embedded particle image format"));
    }
    let (width, height) = reader.into_dimensions().map_err(io::Error::other)?;
    count([width, height])?;
    if request["metadata_only"].as_bool().unwrap_or(false) {
        return Ok((json!({"size":0,"width":width,"height":height}), vec![]));
    }
    let pixels = ImageReader::with_format(Cursor::new(content), format)
        .decode()
        .map_err(io::Error::other)?
        .into_rgba8()
        .into_raw();
    Ok((
        json!({"size":pixels.len(),"width":width,"height":height}),
        pixels,
    ))
}

pub fn encode(request: &Value, mut input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let size = dimensions(request)?;
    let mut pixels = vec![0; count(size)?];
    input.read_exact(&mut pixels)?;
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected image data"));
    }
    let mut encoded = Vec::new();
    PngEncoder::new(&mut encoded)
        .write_image(&pixels, size[0], size[1], ExtendedColorType::Rgba8)
        .map_err(io::Error::other)?;
    Ok((json!({"size":encoded.len()}), encoded))
}
