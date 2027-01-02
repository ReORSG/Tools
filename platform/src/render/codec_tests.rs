use super::codec;
use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use std::io::Write;

const PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 255, 0, 128];

fn png() -> Vec<u8> {
    codec::encode(&json!({"dimensions":[2,1]}), PIXELS.as_slice())
        .unwrap()
        .1
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn concatenated_gzip(bytes: &[u8]) -> Vec<u8> {
    let (first, second) = bytes.split_at(bytes.len() / 2);
    [gzip(first), gzip(second)].concat()
}

#[test]
fn png_roundtrip_preserves_rgba() {
    let (_, decoded) = codec::decode(&json!({}), png().as_slice()).unwrap();
    assert_eq!(decoded, PIXELS);
}

#[test]
fn validation_rejects_corrupt_png_end_chunk() {
    let mut encoded = png();
    *encoded.last_mut().unwrap() ^= 1;
    let error = codec::decode(&json!({"validate_only":true}), encoded.as_slice()).unwrap_err();
    assert_eq!(error.to_string(), "Incomplete or corrupt PNG stream");
}

#[test]
fn embedded_png_decodes_raw_and_gzip_members() {
    let png = png();
    for encoded in [&png, &gzip(&png), &concatenated_gzip(&png)] {
        let (_, decoded) = codec::decode(&json!({"embedded":true}), encoded.as_slice()).unwrap();
        assert_eq!(decoded, PIXELS);
    }
}

#[test]
fn embedded_gzip_rejects_truncated_final_member() {
    let mut truncated = concatenated_gzip(&png());
    truncated.truncate(truncated.len() - 4);
    let error = codec::decode(&json!({"embedded":true}), truncated.as_slice()).unwrap_err();
    assert!(error.to_string().starts_with("Invalid gzip embedded image"));
}

#[test]
fn embedded_gzip_limits_decompressed_size() {
    const MAX_BYTES: usize = 16 * 1024 * 1024;
    let oversized = gzip(&vec![0; MAX_BYTES + 1]);
    let error = codec::decode(&json!({"embedded":true}), oversized.as_slice()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Invalid decompressed embedded image size"
    );
}
