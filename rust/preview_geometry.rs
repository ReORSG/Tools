use scene_logic::button::pressed_transform;
use scene_logic::drawing::Rect;
use scene_logic::geometry::{Affine, SCENE_HEIGHT, SCENE_WIDTH};
use scene_logic::uv::{TextureSize, UvRect};
use std::cell::Cell;

pub const WORLD_TO_CANVAS: Affine =
    Affine([1.0, 0.0, 0.0, -1.0, SCENE_WIDTH / 2.0, SCENE_HEIGHT / 2.0]);
pub const RASTER_TO_LOCAL: Affine = Affine([1.0, 0.0, 0.0, -1.0, 0.0, 0.0]);

thread_local! {
    static SPRITE: Cell<Affine> = const { Cell::new(Affine::IDENTITY) };
    static COVER: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_geometry(
    px: f64,
    py: f64,
    sx: f64,
    sy: f64,
    angle: f64,
    flip: u32,
    press: f64,
) {
    let matrix = Affine::placement([px, py], [sx, sy], angle, [flip & 1 != 0, flip & 2 != 0]);
    let matrix = pressed_transform(matrix, press).unwrap_or(matrix);
    // Convert the Y-up Scene transform to the Y-down editor canvas.
    SPRITE.set(WORLD_TO_CANVAS.compose(matrix));
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_matrix(index: usize) -> f64 {
    SPRITE.get().compose(RASTER_TO_LOCAL).0[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_project(x: f64, y: f64, axis: usize) -> f64 {
    SPRITE.get().project([x, y])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_hit(x: f64, y: f64, left: f64, bottom: f64, right: f64, top: f64) -> u32 {
    let rect = Rect {
        origin: [left, bottom],
        size: [right - left, top - bottom],
    };
    u32::from(
        SPRITE
            .get()
            .unproject([x, y])
            .is_some_and(|point| rect.contains(point)),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn backdrop_geometry(width: u32, height: u32) -> u32 {
    let Some(texture) = TextureSize::new(width, height) else {
        return 0;
    };
    let [u0, v0, u1, v1] = UvRect::background_cover(texture).edges();
    let [width, height] = texture.extent();
    COVER.set([
        u0 * width,
        v0 * height,
        (u1 - u0) * width,
        (v1 - v0) * height,
    ]);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn backdrop_source(index: usize) -> f64 {
    COVER.get()[index]
}
