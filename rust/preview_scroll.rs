use crate::preview_geometry::{
    WORLD_TO_CANVAS, editor_canvas_bounds, preview_viewport, round_editor, sprite_local_bounds,
    sprite_placement_matrix,
};
use crate::scroll_policy::command_changes;
use scene_logic::drawing::{ContentBounds, Rect};
use scene_logic::scroll::{ScrollPosition, ScrollViewport, last_scroll_target, wheel_delta};
use serde_json::{Value, json};
use std::cell::Cell;
use std::cell::RefCell;

const HANDLE_HEIGHT: f64 = 22.0;
const HANDLE_MAX_WIDTH: f64 = 220.0;
const BORDER_HIT_RADIUS: f64 = 5.0;
const DRAG_THRESHOLD: f64 = 3.0;
const POSITION_LIMIT: f64 = 1_000_000.0;
const DELTA_TOLERANCE: f64 = 1e-7;

#[derive(Clone, Copy)]
struct ScrollGeometry {
    viewport: ScrollViewport,
    clip: Option<Rect>,
    content: ContentBounds,
}

pub(crate) fn active_viewport() -> Option<ScrollViewport> {
    SCROLL.get().map(|geometry| geometry.viewport)
}

pub(crate) fn reverse_scroll_x([x, y]: [f64; 2]) -> [f64; 2] {
    // Editor translation = [-shared X offset, shared Y offset].
    [-x, y]
}

pub(crate) fn preview_scroll_position(
    viewport: ScrollViewport,
    translation: [f64; 2],
) -> Option<ScrollPosition> {
    viewport.position(reverse_scroll_x(translation))
}

thread_local! {
    static SCROLL: Cell<Option<ScrollGeometry>> = const { Cell::new(None) };
    static WHEEL: Cell<[f64; 2]> = const { Cell::new([0.0; 2]) };
    static WHEEL_POSITION: Cell<[f64; 2]> = const { Cell::new([0.0; 2]) };
    static GROUP_OVERRIDES: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    static EDITOR_HANDLE: Cell<Option<Rect>> = const { Cell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_handle(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    unit: f64,
    padded_text_width: f64,
) -> bool {
    EDITOR_HANDLE.set(None);
    let Some([[left, top], [right, bottom]]) = editor_canvas_bounds() else {
        return false;
    };
    if ![
        x,
        y,
        w,
        h,
        unit,
        padded_text_width,
        left,
        top,
        right,
        bottom,
    ]
    .into_iter()
    .all(f64::is_finite)
        || unit <= 0.0
        || w <= 0.0
        || h <= 0.0
        || padded_text_width < 0.0
        || x > right
        || x + w < left
        || y > bottom
        || y + h < top
    {
        return false;
    }
    // Handle extent = measured label plus padding, capped to the visible canvas and CSS limit.
    let width = (right - left)
        .min(HANDLE_MAX_WIDTH * unit)
        .min(padded_text_width);
    let height = HANDLE_HEIGHT * unit;
    let rect = Rect {
        origin: [
            x.min(right - width).max(left),
            (y - height).min(bottom - height).max(top),
        ],
        size: [width, height],
    };
    EDITOR_HANDLE.set(Some(rect));
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_handle_value(index: usize) -> f64 {
    EDITOR_HANDLE.get().map_or(0.0, |rect| {
        [rect.origin[0], rect.origin[1], rect.size[0], rect.size[1]][index]
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_handle_hit(x: f64, y: f64) -> bool {
    EDITOR_HANDLE
        .get()
        .is_some_and(|rect| rect.contains([x, y]))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_border_hit(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    px: f64,
    py: f64,
    unit: f64,
) -> bool {
    // Border tolerance in logical coordinates = CSS hit radius × logical units per CSS pixel.
    let radius = BORDER_HIT_RADIUS * unit;
    (x - radius..=x + w + radius).contains(&px)
        && (y - radius..=y + h + radius).contains(&py)
        && [
            (px - x).abs(),
            (px - x - w).abs(),
            (py - y).abs(),
            (py - y - h).abs(),
        ]
        .into_iter()
        .any(|distance| distance <= radius)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_drag_moved(dx: f64, dy: f64) -> bool {
    dx.hypot(dy) >= DRAG_THRESHOLD
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scroll_drag_position(
    origin: f64,
    delta: f64,
    snap: bool,
    step: f64,
) -> f64 {
    // Destination = original + pointer displacement, optionally rounded to the authored grid.
    let position = if delta.abs() < DELTA_TOLERANCE {
        origin
    } else if snap {
        round_editor((origin + delta) / step) * step
    } else {
        origin + delta
    };
    position.clamp(-POSITION_LIMIT, POSITION_LIMIT)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_apply_commands() -> u32 {
    GROUP_OVERRIDES.with_borrow_mut(Vec::clear);
    super::preview_layout::with_input(|bytes| {
        let Ok((groups, source, events)) =
            serde_json::from_slice::<(Vec<(String, bool)>, Option<String>, Value)>(bytes)
        else {
            return 0;
        };
        let visible = groups
            .iter()
            .map(|(name, open)| (name.as_str(), *open))
            .collect();
        let button = json!({"events": events});
        let Ok(pending) = command_changes(&visible, source.as_deref(), &button) else {
            return 0;
        };
        GROUP_OVERRIDES.with_borrow_mut(|overrides| {
            overrides.extend(groups.iter().map(|(name, _)| {
                pending
                    .get(name.as_str())
                    .map_or(-1, |&open| i32::from(open))
            }));
        });
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_group_override(index: usize) -> i32 {
    GROUP_OVERRIDES.with_borrow(|overrides| overrides.get(index).copied().unwrap_or(-1))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_pick(x: f64, y: f64) -> i32 {
    let Some(view) = preview_viewport() else {
        return -1;
    };
    super::preview_layout::with_input(|bytes| {
        let Ok(groups) = serde_json::from_slice::<Vec<Value>>(bytes) else {
            return -1;
        };
        last_scroll_target(
            view,
            [x, y],
            groups.iter().enumerate().filter_map(|(index, group)| {
                scroll_candidate(group).map(|viewport| (index, viewport))
            }),
        )
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(-1)
    })
}

fn scroll_candidate(group: &Value) -> Option<ScrollViewport> {
    if group[0] != true {
        return None;
    }
    ScrollViewport::new(
        [group[1].as_f64()?, group[2].as_f64()?],
        [group[3].as_f64()?, group[4].as_f64()?],
        [false; 2],
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_wheel(dx: f64, dy: f64, mode: u32, shift: u32, axes: u32) -> u32 {
    WHEEL.set([0.0; 2]);
    let Some(delta) = wheel_delta([axes & 1 != 0, axes & 2 != 0], [dx, dy], mode, shift != 0)
    else {
        return 0;
    };
    WHEEL.set(reverse_scroll_x(delta).map(|offset| if offset == 0.0 { 0.0 } else { offset }));
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_wheel_delta(axis: usize) -> f64 {
    WHEEL.get()[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_apply_wheel(x: f64, y: f64) -> u32 {
    WHEEL_POSITION.set([x, y]);
    let Some(geometry) = SCROLL.get() else {
        return 0;
    };
    let Some(current) = preview_scroll_position(geometry.viewport, [x, y]) else {
        return 0;
    };
    let delta = WHEEL.get();
    if delta == [0.0; 2] {
        return 0;
    }
    let Some(next) = geometry.viewport.move_offset(
        current,
        reverse_scroll_x(delta),
        geometry.content.rect().ok().flatten(),
    ) else {
        return 0;
    };
    let next = next.offset();
    let next = reverse_scroll_x(next);
    if (next[0] - x).abs() + (next[1] - y).abs() < 1e-7 {
        return 0;
    }
    WHEEL_POSITION.set(next.map(|offset| if offset == 0.0 { 0.0 } else { offset }));
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_wheel_position(axis: usize) -> f64 {
    WHEEL_POSITION.get()[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_geometry(x: f64, y: f64, width: f64, height: f64, axes: u32) -> u32 {
    let viewport = ScrollViewport::new([x, y], [width, height], [axes & 1 != 0, axes & 2 != 0]);
    SCROLL.set(viewport.map(|viewport| ScrollGeometry {
        viewport,
        clip: preview_viewport().and_then(|view| view.surface_clip(Some(viewport.rect))),
        content: ContentBounds::default(),
    }));
    u32::from(viewport.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_content_point(canvas_x: f64, canvas_y: f64) {
    let Some(mut geometry) = SCROLL.get() else {
        return;
    };
    let Some(point) = WORLD_TO_CANVAS.unproject([canvas_x, canvas_y]) else {
        return;
    };
    if geometry.content.include(point).is_ok() {
        SCROLL.set(Some(geometry));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_content_sprite(left: f64, bottom: f64, right: f64, top: f64) {
    let Some(mut geometry) = SCROLL.get() else {
        return;
    };
    let rect = sprite_local_bounds([left, bottom, right, top]);
    if geometry
        .content
        .include_transformed(rect, sprite_placement_matrix())
        .is_ok()
    {
        SCROLL.set(Some(geometry));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_frame(index: usize) -> f64 {
    let Some(geometry) = SCROLL.get() else {
        return 0.0;
    };
    let Rect {
        origin: [x, y],
        size: [width, height],
    } = geometry.viewport.rect;
    let [left, top] = WORLD_TO_CANVAS.project([x, y + height]);
    [left, top, width, height][index]
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_has_clip() -> u32 {
    u32::from(SCROLL.get().is_some_and(|geometry| geometry.clip.is_some()))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_clip(index: usize) -> f64 {
    let clip = SCROLL.get().and_then(|geometry| geometry.clip);
    clip.map_or(0.0, |clip| {
        let [left, top] = clip.origin;
        let [width, height] = clip.size;
        [left, top, width, height][index]
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_limit(axis: usize, upper: u32) -> f64 {
    let Some(geometry) = SCROLL.get() else {
        return 0.0;
    };
    let [horizontal, vertical] = geometry
        .viewport
        .offset_limits(geometry.content.rect().ok().flatten());
    let edge = usize::from(upper != 0);
    // Editor translation X is the negative logical offset, so its endpoints are reversed.
    let limit = match axis {
        0 => -horizontal[1 - edge],
        1 => vertical[edge],
        _ => 0.0,
    };
    if limit == 0.0 { 0.0 } else { limit }
}
