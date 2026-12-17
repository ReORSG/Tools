use scene_logic::{
    geometry::Affine,
    uv::{PixelRect, TextureSize, UvRect},
};
use std::cell::Cell;

const HANDLE_TOLERANCE: f64 = 11.0;
// Handle indices 0–7 run clockwise from the top-left corner (NW, N, NE, E, SE, S, SW, W).
const MOVE: usize = 8;
const DRAW: usize = 9;

#[derive(Clone, Copy)]
struct UvDrag {
    texture: TextureSize,
    rect: PixelRect,
    start: [u32; 2],
    mode: usize,
}

thread_local! {
    static UV_RESULT: Cell<[f64; 8]> = const { Cell::new([0.0; 8]) };
    static UV_PROJECTION: Cell<(Affine, [f64; 2])> = const { Cell::new((Affine::IDENTITY, [1.0; 2])) };
    static UV_HANDLES: Cell<[[f64; 2]; 8]> = const { Cell::new([[0.0; 2]; 8]) };
    static UV_DRAG: Cell<Option<UvDrag>> = const { Cell::new(None) };
    static UV_DRAG_RESULT: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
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

fn projected_texture() -> Option<TextureSize> {
    let extent = UV_PROJECTION.get().1;
    if !extent
        .into_iter()
        .all(|value| value.fract() == 0.0 && (1.0..=f64::from(u32::MAX)).contains(&value))
    {
        return None;
    }
    TextureSize::new(extent[0] as u32, extent[1] as u32)
}

fn pixel_rect(texture: TextureSize, values: [f64; 4]) -> Option<PixelRect> {
    if !values
        .iter()
        .all(|n| (0.0..=f64::from(u32::MAX)).contains(n) && n.fract() == 0.0)
    {
        return None;
    }
    let [x, y, w, h] = values.map(|n| n as u32);
    PixelRect::new([x, y], [w, h], texture)
}

fn handle_points(rect: PixelRect) -> [[f64; 2]; 8] {
    let [x, y] = rect.origin().map(f64::from);
    let [w, h] = rect.size().map(f64::from);
    // Corners are origin + extent; the four edge handles are their midpoints.
    [
        [x, y],
        [x + w / 2.0, y],
        [x + w, y],
        [x + w, y + h / 2.0],
        [x + w, y + h],
        [x + w / 2.0, y + h],
        [x, y + h],
        [x, y + h / 2.0],
    ]
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_handles(x: f64, y: f64, w: f64, h: f64) -> bool {
    let Some(rect) = projected_texture().and_then(|texture| pixel_rect(texture, [x, y, w, h]))
    else {
        return false;
    };
    let transform = UV_PROJECTION.get().0;
    UV_HANDLES.set(handle_points(rect).map(|point| transform.project(point)));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_handle_value(index: usize, axis: usize) -> f64 {
    UV_HANDLES.get()[index][axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_handle_pick(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    pointer_x: f64,
    pointer_y: f64,
) -> i32 {
    if !preview_uv_handles(x, y, w, h) || ![pointer_x, pointer_y].into_iter().all(f64::is_finite) {
        return -1;
    }
    if let Some(index) = UV_HANDLES.get().iter().position(|point| {
        (pointer_x - point[0]).abs() <= HANDLE_TOLERANCE
            && (pointer_y - point[1]).abs() <= HANDLE_TOLERANCE
    }) {
        return index as i32;
    }
    let px = preview_uv_pointer(pointer_x, pointer_y, 0);
    let py = preview_uv_pointer(pointer_x, pointer_y, 1);
    if (x..=x + w).contains(&px) && (y..=y + h).contains(&py) {
        MOVE as i32
    } else {
        DRAW as i32
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_drag_begin(
    mode: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    start_x: u32,
    start_y: u32,
) -> bool {
    UV_DRAG.set(None);
    let Some(texture) = projected_texture() else {
        return false;
    };
    let Some(rect) = pixel_rect(texture, [x, y, w, h]) else {
        return false;
    };
    let [width, height] = texture.extent().map(|value| value as u32);
    if mode > DRAW || start_x > width || start_y > height {
        return false;
    }
    UV_DRAG.set(Some(UvDrag {
        texture,
        rect,
        start: [start_x, start_y],
        mode,
    }));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_drag_update(x: u32, y: u32) -> bool {
    let Some(drag) = UV_DRAG.get() else {
        return false;
    };
    let Some(rect) = edited_rect(drag, x, y) else {
        return false;
    };
    let [x, y] = rect.origin();
    let [w, h] = rect.size();
    UV_DRAG_RESULT.set([x, y, w, h]);
    true
}

fn edited_rect(drag: UvDrag, x: u32, y: u32) -> Option<PixelRect> {
    let [width, height] = drag.texture.extent().map(|value| value as u32);
    let [x, y] = [x.min(width), y.min(height)];
    let [sx, sy] = drag.start;
    let [mut left, mut top] = drag.rect.origin();
    let [w, h] = drag.rect.size();
    let (mut right, mut bottom) = (left + w, top + h);
    if drag.mode == MOVE {
        // Preserve crop size while translating: new origin = clamp(original + pointer delta).
        left =
            (i64::from(left) + i64::from(x) - i64::from(sx)).clamp(0, i64::from(width - w)) as u32;
        top =
            (i64::from(top) + i64::from(y) - i64::from(sy)).clamp(0, i64::from(height - h)) as u32;
        right = left + w;
        bottom = top + h;
    } else if drag.mode == DRAW {
        // Draw from either direction, keeping at least one pixel even at the far boundary.
        (left, right) = (sx.min(x), sx.max(x));
        (top, bottom) = (sy.min(y), sy.max(y));
        if left == right {
            right = left.saturating_add(1).min(width);
            left = right - 1;
        }
        if top == bottom {
            bottom = top.saturating_add(1).min(height);
            top = bottom - 1;
        }
    } else {
        if matches!(drag.mode, 0 | 6 | 7) {
            left = x.min(right - 1);
        }
        if matches!(drag.mode, 2..=4) {
            right = x.max(left + 1);
        }
        if matches!(drag.mode, 0..=2) {
            top = y.min(bottom - 1);
        }
        if matches!(drag.mode, 4..=6) {
            bottom = y.max(top + 1);
        }
    }
    PixelRect::new([left, top], [right - left, bottom - top], drag.texture)
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_nudge(
    width: u32,
    height: u32,
    field: usize,
    direction: i32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> bool {
    let Some(texture) = TextureSize::new(width, height) else {
        return false;
    };
    let Some(rect) = pixel_rect(texture, [x, y, w, h]) else {
        return false;
    };
    if !matches!(direction, -1 | 1) {
        return false;
    }
    let [x, y] = rect.origin();
    let [w, h] = rect.size();
    // Field order: x, y, w, h, u0, v0, u1, v1. Each wheel step is one pixel.
    let (mode, start, axis) = match field {
        0 => (MOVE, [x, y], 0),
        1 => (MOVE, [x, y], 1),
        2 | 6 => (3, [x + w, y], 0),
        3 | 7 => (5, [x, y + h], 1),
        4 => (7, [x, y], 0),
        5 => (1, [x, y], 1),
        _ => return false,
    };
    let mut target = start;
    // Nudge the selected edge or origin, then reuse the same clipping as pointer editing.
    target[axis] = start[axis].saturating_add_signed(direction);
    let Some(rect) = edited_rect(
        UvDrag {
            texture,
            rect,
            start,
            mode,
        },
        target[0],
        target[1],
    ) else {
        return false;
    };
    store_uv_result(rect, texture) != 0
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_drag_value(index: usize) -> u32 {
    UV_DRAG_RESULT.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_uv_drag_end() {
    UV_DRAG.set(None);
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
        pixel_rect(texture, values)
    } else {
        UvRect::new(values).and_then(|uv| uv.pixels(texture))
    };
    let Some(rect) = rect else {
        return 0;
    };
    store_uv_result(rect, texture)
}

fn store_uv_result(rect: PixelRect, texture: TextureSize) -> u32 {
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
