use super::font;
use serde_json::json;

#[test]
fn font_rejects_invalid_bytes() {
    let request = json!({"text":"test","face":0,"font_size":20,"spacing":4});
    assert!(font::render(&request, b"invalid font".as_slice()).is_err());
}

#[test]
fn font_rejects_out_of_range_size_before_parsing_bytes() {
    for size in [0, 513] {
        let request = json!({"text":"test","face":0,"font_size":size,"spacing":4});
        let error = font::render(&request, b"invalid font".as_slice()).unwrap_err();
        assert_eq!(error.to_string(), "Invalid font size", "size = {size}");
    }
}

#[test]
#[ignore = "requires a locally installed test font supplied by TOOLS_TEST_FONT"]
fn native_font_measure_and_render_multiline() {
    let bytes =
        std::fs::read(std::env::var_os("TOOLS_TEST_FONT").expect("test font path")).unwrap();
    let face = std::env::var("TOOLS_TEST_FACE")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    let mut request = json!({"text":"Start\nQuest \u{65e5}\u{672c} \u{05d0}\u{05d1}","face":face,"font_size":32,"spacing":6});
    let (metadata, empty) = font::render(&request, bytes.as_slice()).unwrap();
    assert!(empty.is_empty());
    let [left, top, right, bottom]: [f64; 4] =
        serde_json::from_value(metadata["bounds"].clone()).unwrap();
    assert!(right > left && bottom > top);
    let dimensions = [
        (right.ceil() - left.floor()) as usize,
        (bottom.ceil() - top.floor()) as usize,
    ];
    request["dimensions"] = json!(dimensions);
    request["origin"] = json!([-left.floor(), -top.floor()]);
    request["color"] = json!([51, 170, 119, 204]);
    let (_, pixels) = font::render(&request, bytes.as_slice()).unwrap();
    assert_eq!(pixels.len(), dimensions[0] * dimensions[1] * 4);
    assert!(
        pixels
            .chunks_exact(4)
            .any(|pixel| pixel == [51, 170, 119, 204])
    );
    assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] == 0));
    assert_eq!(font::render(&request, bytes.as_slice()).unwrap().1, pixels);
    request["face"] = json!(9999);
    assert!(font::render(&request, bytes.as_slice()).is_err());
}
