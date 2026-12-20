use super::{affine, blend, codec, framebuffer, gpu, raster, resize};
use serde_json::json;

fn pixels(values: &[u8]) -> Vec<u8> {
    values.iter().flat_map(|&v| [v, 0, 0, 255]).collect()
}

#[test]
fn repeated_crop_mirror_and_sheet_offsets() {
    let first = pixels(&[1, 2, 3, 4]);
    let second = pixels(&[5, 6]);
    let (_,result)=raster::render(&json!({"dimensions":[5,3],"sources":[[2,2],[1,2]],"patches":[[0,[0,0],[4,3],[0,0,2,2],true],[1,[4,0],[1,2],[0,0,1,2],false]]}),[first,second].concat().as_slice()).unwrap();
    assert_eq!(
        result.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(),
        [2, 1, 2, 1, 5, 4, 3, 4, 3, 6, 2, 1, 2, 1, 0]
    );
    assert_eq!(&result[result.len() - 4..], &[0; 4]);
}

#[test]
fn trimmed_atlas_rotation_and_transparent_padding() {
    let source = pixels(&[1, 2, 3, 4, 5, 6]);
    let (_, result) = raster::restore_atlas(
        &json!({"source":[2,3],"dimensions":[4,3],"origin":[1,1],"turns":1}),
        source.as_slice(),
    )
    .unwrap();
    assert_eq!(
        result.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(),
        [0, 0, 0, 0, 0, 2, 4, 6, 0, 1, 3, 5]
    );
    assert_eq!(&result[..4], &[0; 4]);
}

#[test]
fn linear_resize_and_affine_preserve_straight_alpha() {
    let source = [255, 0, 0, 255, 0, 255, 0, 0];
    let (_, result) = resize::resize(
        &json!({"source":[2,1],"dimensions":[3,1]}),
        source.as_slice(),
    )
    .unwrap();
    assert_eq!(result, [255, 0, 0, 255, 255, 0, 0, 128, 0, 0, 0, 0]);
    let (_, result) = affine::transform(
        &json!({"source":[2,1],"dimensions":[1,1],"coefficients":[1,0,0.5,0,1,0],"method":2}),
        source.as_slice(),
    )
    .unwrap();
    assert_eq!(result, [255, 0, 0, 127]);
}

#[test]
fn sprite_clipping_and_inverse_transform_use_viewport_coordinates() {
    let source = pixels(&[1, 2, 3, 4]);
    let (meta, result) = affine::sprite(
        &json!({"source":[2,2],"viewport":[2,2],"matrix":[1,0,0,1,-1,0],"method":2}),
        source.as_slice(),
    )
    .unwrap();
    assert_eq!(meta["origin"], json!([0, 0]));
    assert_eq!(meta["dimensions"], json!([2, 2]));
    assert_eq!(result, [2, 0, 0, 255, 0, 0, 0, 0, 4, 0, 0, 255, 0, 0, 0, 0]);
    let (_, offscreen) = affine::sprite(
        &json!({"source":[2,2],"viewport":[2,2],"matrix":[1,0,0,1,20,20],"method":2}),
        source.as_slice(),
    )
    .unwrap();
    assert!(offscreen.is_empty());
}

#[test]
fn camera_pivot_and_axis_flips_are_shared_by_cpu_and_gpu() {
    let request = json!({"matrix":[1,0,0,1,4,6],"pivot":[0.25,0.75],"view":{"scale":2,"camera":[3,1],"flip_x":true,"flip_y":false,"flip_screen_y":false}});
    let matrix = affine::screen_matrix(&request, [8, 4], [100, 80]).unwrap();
    // The mirrored texture X origin is 6, Y origin is 1; camera shifts the bone position by (-3,-1).
    assert_eq!(matrix, [-2., 0., 0., 2., 64., 28.]);
}

#[test]
fn blend_and_framebuffer_conversion_match_integer_contract() {
    let (_, result) = blend::blend(
        &json!({"dimensions":[1,1],"blend":[770,771],"tint":[255,255,255,255]}),
        [0, 0, 255, 255, 255, 0, 0, 128].as_slice(),
    )
    .unwrap();
    assert_eq!(result, [128, 0, 127, 255]);
    let (_, result) = framebuffer::readback(
        &json!({"dimensions":[1,2],"transparent":true}),
        [50, 25, 0, 100, 0, 50, 0, 100].as_slice(),
    )
    .unwrap();
    assert_eq!(result, [0, 128, 0, 100, 128, 64, 0, 100]);
}

#[test]
fn codec_roundtrip_rejects_corrupt_png_end_chunk() {
    let source = [255, 0, 0, 255, 0, 255, 0, 128];
    let (_, mut encoded) = codec::encode(&json!({"dimensions":[2,1]}), source.as_slice()).unwrap();
    let (_, decoded) = codec::decode(&json!({}), encoded.as_slice()).unwrap();
    assert_eq!(decoded, source);
    *encoded.last_mut().unwrap() ^= 1;
    assert!(codec::decode(&json!({"validate_only":true}), encoded.as_slice()).is_err());
}

#[test]
fn embedded_gzip_images_decode_all_members_and_reject_corruption() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    let source = [255, 0, 0, 255, 0, 255, 0, 128];
    let (_, png) = codec::encode(&json!({"dimensions":[2,1]}), source.as_slice()).unwrap();
    let split = png.len() / 2;
    let concatenated = [gzip(&png[..split]), gzip(&png[split..])].concat();
    let request = json!({"embedded":true});
    for encoded in [png.clone(), gzip(&png), concatenated.clone()] {
        let (_, decoded) = codec::decode(&request, encoded.as_slice()).unwrap();
        assert_eq!(decoded, source);
    }
    let mut truncated = concatenated;
    truncated.truncate(truncated.len() - 4);
    assert!(codec::decode(&request, truncated.as_slice()).is_err());
    let oversized = gzip(&vec![0; 16 * 1024 * 1024 + 1]);
    assert!(codec::decode(&request, oversized.as_slice()).is_err());
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn native_gpu_reuses_device_and_preserves_sprite_order() {
    let mut renderer = gpu::Renderer::new().unwrap();
    for tint in [[255, 255, 255, 255], [128, 255, 255, 255]] {
        let metadata = serde_json::to_vec(&json!([
            {"size":[1,1],"affine":[1,0,0,1,0,0],"tint":[255,255,255,255],"blend":[770,771]},
            {"size":[1,1],"affine":[1,0,0,1,0,0],"tint":tint,"blend":[770,771]}
        ]))
        .unwrap();
        let size = metadata.len();
        let content = [metadata, vec![0, 0, 255, 255, 255, 0, 0, 255]].concat();
        let (_, result) = gpu::render_with(
            &mut renderer,
            &json!({"dimensions":[1,1],"metadata_size":size}),
            content.as_slice(),
        )
        .unwrap();
        assert_eq!(result, [tint[0], 0, 0, 255]);
    }
}
