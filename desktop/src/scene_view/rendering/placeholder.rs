use crate::scene_view::{AssetImage, AssetRef, Ready, Value, egui, scene};
pub(in crate::scene_view) fn placeholder(
    ctx: &egui::Context,
    reference: &AssetRef,
    value: &Value,
    id: u32,
    key: Value,
) -> Ready {
    use scene_logic::{drawing::DrawPatch, edit::Kind, uv::UvRect};
    const SIDE: u32 = 64;
    let kind = reference.parts().0;
    let size = match kind {
        Kind::Background => [
            scene_logic::geometry::SCENE_WIDTH,
            scene_logic::geometry::SCENE_HEIGHT,
        ],
        Kind::Window => std::array::from_fn(|axis| {
            let extent = value["size"][["width", "height"][axis]]
                .as_f64()
                .unwrap_or(f64::from(SIDE));
            let scale = value[["sx", "sy"][axis]].as_f64().unwrap_or(1.0).abs();
            // Window scaling is applied to local geometry instead of the placement matrix.
            let result = extent * scale;
            if result.is_finite() && result > 0.0 {
                result
            } else {
                f64::from(SIDE)
            }
        }),
        _ => [f64::from(SIDE); 2],
    };
    let mut rgba = vec![0; (SIDE * SIDE * 4) as usize];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let edge = (!(2..SIDE - 2).contains(&x) && y % 12 < 7)
                || (!(2..SIDE - 2).contains(&y) && x % 12 < 7);
            if edge {
                let index = ((y * SIDE + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[255, 184, 64, 255]);
            }
        }
    }
    let pixels = scene::Pixels::new([SIDE; 2], rgba);
    let texture = ctx.load_texture(
        reference.as_str(),
        egui::ColorImage::from_rgba_unmultiplied([SIDE as usize; 2], &pixels.rgba),
        egui::TextureOptions::NEAREST,
    );
    let bounds = scene::centered(size);
    Ready {
        image: AssetImage {
            pixels,
            bounds,
            patches: vec![DrawPatch {
                texture: id,
                local: bounds,
                uv: UvRect::FULL,
                flip_x: false,
                repeat: None,
            }],
        },
        key,
        texture,
        alternate: None,
        failed: true,
    }
}
pub(in crate::scene_view) fn missing_visual(
    ctx: &egui::Context,
    prepared: &scene_logic::document::PreparedDocument<'_>,
    reference: &AssetRef,
) -> Ready {
    let node = &prepared.layout.nodes[reference];
    let id = prepared
        .layout
        .nodes
        .keys()
        .position(|key| key == reference)
        .unwrap_or_default() as u32;
    placeholder(ctx, reference, node.data, id, node.data.clone())
}
