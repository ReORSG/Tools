use scene_logic::{
    geometry::Affine,
    uv::{PixelRect, TextureSize, UvRect},
};
use std::cell::Cell;

thread_local! {
    static UV_RESULT: Cell<[f64; 8]> = const { Cell::new([0.0; 8]) };
    static UV_PROJECTION: Cell<(Affine, [f64; 2])> = const { Cell::new((Affine::IDENTITY, [1.0; 2])) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_projection(
    width: f64,
    height: f64,
    left: f64,
    top: f64,
    display_width: f64,
    display_height: f64,
) {
    // Preview scale = display extent / source extent, independently per axis.
    let transform = Affine::placement(
        [left, top],
        [display_width / width, display_height / height],
        0.0,
        [false; 2],
    );
    UV_PROJECTION.set((transform, [width, height]));
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_project(x: f64, y: f64, axis: usize) -> f64 {
    UV_PROJECTION.get().0.project([x, y])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_pointer(x: f64, y: f64, axis: usize) -> f64 {
    let (transform, extent) = UV_PROJECTION.get();
    transform.unproject([x, y]).map_or(0.0, |point| {
        // Round the clamped pointer position to the nearest editable pixel edge.
        point[axis].clamp(0.0, extent[axis]).round()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_convert(
    width: u32,
    height: u32,
    pixels: u32,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
) -> u32 {
    let Some(texture) = TextureSize::new(width, height) else {
        return 0;
    };
    let values = [a, b, c, d];
    let rect = if pixels == 1 {
        if !values
            .iter()
            .all(|n| (0.0..=f64::from(u32::MAX)).contains(n) && n.fract() == 0.0)
        {
            return 0;
        }
        let [x, y, w, h] = values.map(|n| n as u32);
        PixelRect::new([x, y], [w, h], texture)
    } else {
        UvRect::new(values).and_then(|uv| uv.pixels(texture))
    };
    let Some(rect) = rect else {
        return 0;
    };
    let Some(uv) = rect.authored_uv(texture) else {
        return 0;
    };
    let [x, y] = rect.origin().map(f64::from);
    let [w, h] = rect.size().map(f64::from);
    let [u0, v0, u1, v1] = uv.edges();
    UV_RESULT.set([x, y, w, h, u0, v0, u1, v1]);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_value(index: usize) -> f64 {
    UV_RESULT.get()[index]
}
