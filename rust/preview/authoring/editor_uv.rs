use scene_logic::uv::{PixelRect, TextureSize};

pub const MOVE: usize = 8;
pub const DRAW: usize = 9;
pub const HANDLE_TOLERANCE: f64 = 11.0;

#[derive(Clone, Copy)]
pub struct UvDrag {
    pub texture: TextureSize,
    pub rect: PixelRect,
    pub start: [u32; 2],
    pub mode: usize,
}

pub fn handle_points(rect: PixelRect) -> [[f64; 2]; 8] {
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

pub fn edited_rect(drag: UvDrag, x: u32, y: u32) -> Option<PixelRect> {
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

pub fn nudge_rect(
    texture: TextureSize,
    rect: PixelRect,
    field: usize,
    direction: i32,
) -> Option<PixelRect> {
    if !matches!(direction, -1 | 1) {
        return None;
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
        _ => return None,
    };
    let mut target = start;
    target[axis] = start[axis].saturating_add_signed(direction);
    edited_rect(
        UvDrag {
            texture,
            rect,
            start,
            mode,
        },
        target[0],
        target[1],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_drag_uses_pixel_edges_and_preserves_bounds() {
        let texture = TextureSize::new(100, 80).unwrap();
        let rect = PixelRect::new([20, 10], [30, 40], texture).unwrap();
        let drag = UvDrag {
            texture,
            rect,
            start: [25, 15],
            mode: MOVE,
        };
        let moved = edited_rect(drag, 100, 80).unwrap();
        assert_eq!(moved.origin(), [70, 40]);
        assert_eq!(moved.size(), [30, 40]);
        let resized = edited_rect(UvDrag { mode: 0, ..drag }, 99, 79).unwrap();
        assert_eq!(resized.origin(), [49, 49]);
        assert_eq!(resized.size(), [1, 1]);
        let drawn = edited_rect(
            UvDrag {
                mode: DRAW,
                start: [100, 80],
                ..drag
            },
            100,
            80,
        )
        .unwrap();
        assert_eq!(drawn.origin(), [99, 79]);
        assert_eq!(drawn.size(), [1, 1]);
    }
}
