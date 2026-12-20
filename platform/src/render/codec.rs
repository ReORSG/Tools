use crate::path::invalid;
use flate2::read::MultiGzDecoder;
use image::{ExtendedColorType, ImageEncoder, ImageReader, codecs::png::PngEncoder};
use serde_json::{Value, json};
use std::io::{self, Cursor, Read};

const MAX_PIXELS: usize = 40_000_000;
const MAX_BYTES: usize = MAX_PIXELS * 4;
const MAX_EMBEDDED_BYTES: usize = 16 * 1024 * 1024;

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

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            // Reflected IEEE CRC-32 polynomial from the PNG container format.
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();

fn complete_png(data: &[u8]) -> bool {
    let mut cursor = 8;
    while let Some(header) = data.get(cursor..cursor + 8) {
        let length = u32::from_be_bytes(header[..4].try_into().expect("chunk length")) as usize;
        let Some(end) = cursor
            .checked_add(8)
            .and_then(|start| start.checked_add(length))
        else {
            return false;
        };
        let Some(chunk) = data.get(cursor + 4..end) else {
            return false;
        };
        let Some(expected) = data.get(end..end.saturating_add(4)) else {
            return false;
        };
        let crc = chunk.iter().fold(u32::MAX, |crc, &byte| {
            (crc >> 8) ^ CRC_TABLE[((crc ^ u32::from(byte)) & 255) as usize]
        }) ^ u32::MAX;
        if expected != crc.to_be_bytes() {
            return false;
        }
        if &header[4..8] == b"IEND" {
            return length == 0;
        }
        cursor = end + 4;
    }
    false
}

fn complete_jpeg(data: &[u8]) -> bool {
    let mut cursor = 2;
    let mut entropy = false;
    while cursor < data.len() {
        if entropy {
            let Some(offset) = data[cursor..].iter().position(|&byte| byte == 0xff) else {
                return false;
            };
            cursor += offset;
        } else if data[cursor] != 0xff {
            return false;
        }
        while data.get(cursor) == Some(&0xff) {
            cursor += 1;
        }
        let Some(&marker) = data.get(cursor) else {
            return false;
        };
        cursor += 1;
        match marker {
            0xd9 => return true,
            0x00 | 0xd0..=0xd7 if entropy => continue,
            0x01 => continue,
            0xd8 | 0x00 | 0xd0..=0xd7 => return false,
            _ => {}
        }
        let Some(length) = data.get(cursor..cursor + 2) else {
            return false;
        };
        let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
        if length < 2 || length > data.len() - cursor {
            return false;
        }
        cursor += length;
        entropy = marker == 0xda;
    }
    false
}

fn embedded_image(content: Vec<u8>) -> io::Result<Vec<u8>> {
    if content.is_empty() || content.len() > MAX_EMBEDDED_BYTES {
        return Err(invalid("Invalid embedded image size"));
    }
    if !content.starts_with(&[0x1f, 0x8b]) {
        return Ok(content);
    }
    // Decode all gzip members, checking their trailers and bounding the inflated image.
    let mut decoded = Vec::new();
    MultiGzDecoder::new(content.as_slice())
        .take(MAX_EMBEDDED_BYTES as u64 + 1)
        .read_to_end(&mut decoded)
        .map_err(|error| invalid(&format!("Invalid gzip embedded image: {error}")))?;
    if decoded.is_empty() || decoded.len() > MAX_EMBEDDED_BYTES {
        return Err(invalid("Invalid decompressed embedded image size"));
    }
    Ok(decoded)
}

pub fn decode(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let mut content = Vec::new();
    input.take(MAX_BYTES as u64 + 1).read_to_end(&mut content)?;
    if content.len() > MAX_BYTES {
        return Err(invalid("Encoded image exceeds limit"));
    }
    if request["embedded"].as_bool().unwrap_or(false) {
        content = embedded_image(content)?;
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
        return Ok((
            json!({"size":0,"width":width,"height":height,"format":format!("{format:?}").to_ascii_uppercase()}),
            vec![],
        ));
    }
    if format == image::ImageFormat::Png && !complete_png(&content) {
        return Err(invalid("Incomplete or corrupt PNG stream"));
    }
    if format == image::ImageFormat::Jpeg && !complete_jpeg(&content) {
        return Err(invalid("Incomplete JPEG stream"));
    }
    let pixels = ImageReader::with_format(Cursor::new(content), format)
        .decode()
        .map_err(io::Error::other)?
        .into_rgba8()
        .into_raw();
    let pixels = if request["validate_only"].as_bool().unwrap_or(false) {
        Vec::new()
    } else {
        pixels
    };
    Ok((
        json!({"size":pixels.len(),"width":width,"height":height,"format":format!("{format:?}").to_ascii_uppercase()}),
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
