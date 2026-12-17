use crate::window_raster::RasterPatch;
use scene_logic::{
    uv::{TextureSize, UvRect},
    window::{Fill, OutputLimits, SliceMode, Window},
};
use std::cell::{Cell, RefCell};

thread_local! {
    static PATCHES: RefCell<Vec<[u32; 10]>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: Cell<[u32; 2]> = const { Cell::new([0; 2]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn window_scaled_dimension(base: f64, scale: f64) -> f64 {
    // The draft extent is base × scale, rounded to the nearest even pixel
    // at ties, as in the validated SceneLogic window plan.
    (base * scale).round_ties_even()
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patches(
    width: u32,
    height: u32,
    sx: f64,
    sy: f64,
    left: u32,
    right: u32,
    top: u32,
    bottom: u32,
    mode: u32,
    repeat: u32,
    source_width: u32,
    source_height: u32,
    max_side: u32,
    max_pixels: u32,
) -> usize {
    PATCHES.with_borrow_mut(|patches| {
        patches.clear();
        OUTPUT.set([0; 2]);
        let window = Window {
            size: [width, height],
            scale: [sx, sy],
            edges: [[left, right], [top, bottom]],
            mode: match mode {
                0 => SliceMode::Nine,
                1 => SliceMode::Horizontal,
                2 => SliceMode::Vertical,
                _ => return 0,
            },
            fill: if repeat == 0 {
                Fill::Stretch
            } else {
                Fill::Repeat
            },
        };
        let limits = if max_side == 0 && max_pixels == 0 {
            OutputLimits::UNBOUNDED
        } else {
            OutputLimits {
                max_side,
                max_pixels: u64::from(max_pixels),
            }
        };
        if source_width == 0 && source_height == 0 {
            if let Ok(size) = window.output_size(limits) {
                OUTPUT.set(size);
                return 1;
            }
            return 0;
        }
        let Some(texture) = TextureSize::new(source_width, source_height) else {
            return 0;
        };
        let Ok(geometry) = window.geometry(texture, UvRect::FULL, limits) else {
            return 0;
        };
        for patch in geometry.patches {
            let Some(patch) = RasterPatch::from_plan(patch, texture) else {
                patches.clear();
                return 0;
            };
            let [x, y] = patch.crop.origin();
            let [sw, sh] = patch.crop.size();
            let [dx, dy] = patch.origin;
            let [dw, dh] = patch.size;
            // Repeated axes retain the source size, while stretched axes use the destination size.
            let tw = if patch.repeat[0] { sw } else { dw };
            let th = if patch.repeat[1] { sh } else { dh };
            patches.push([x, y, sw, sh, dx, dy, dw, dh, tw, th]);
        }
        OUTPUT.set(geometry.size);
        patches.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn window_output_extent(axis: usize) -> u32 {
    OUTPUT.get()[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patch_count() -> usize {
    PATCHES.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn window_patch_value(patch: usize, field: usize) -> u32 {
    PATCHES.with_borrow(|patches| patches[patch][field])
}
