use crate::preview_geometry::{RASTER_TO_LOCAL, WORLD_TO_CANVAS};
use crate::scroll_policy::command_changes;
use scene_logic::drawing::Rect;
use scene_logic::geometry::{Affine, SCENE_HEIGHT, SCENE_WIDTH, Viewport};
use scene_logic::scroll::ScrollViewport;
use serde_json::{Value, json};
use std::cell::Cell;
use std::cell::RefCell;

const LINE_PIXELS: f64 = 16.0;
const WHEEL_STEP_PIXELS: f64 = 120.0;
const WHEEL_STEP_LIMIT: f64 = 3.0;
const WORLD_UNITS_PER_STEP: f64 = 56.0;

#[derive(Clone, Copy)]
struct ScrollGeometry {
    viewport: ScrollViewport,
    content: Option<ContentBounds>,
}

pub(crate) fn active_viewport() -> Option<ScrollViewport> {
    SCROLL.get().map(|geometry| geometry.viewport)
}

#[derive(Clone, Copy)]
struct ContentBounds {
    min: [f64; 2],
    max: [f64; 2],
}

impl ContentBounds {
    fn rect(self) -> Option<Rect> {
        // The content rectangle spans the min and max corners on each axis.
        let size = std::array::from_fn(|axis| self.max[axis] - self.min[axis]);
        size.into_iter().all(f64::is_finite).then_some(Rect {
            origin: self.min,
            size,
        })
    }
}

thread_local! {
    static SCROLL: Cell<Option<ScrollGeometry>> = const { Cell::new(None) };
    static WHEEL: Cell<[f64; 2]> = const { Cell::new([0.0; 2]) };
    static WHEEL_POSITION: Cell<[f64; 2]> = const { Cell::new([0.0; 2]) };
    static GROUP_OVERRIDES: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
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
    let Some(point) = WORLD_TO_CANVAS.unproject([x, y]) else {
        return -1;
    };
    super::preview_layout::with_input(|bytes| {
        let Ok(groups) = serde_json::from_slice::<Vec<Value>>(bytes) else {
            return -1;
        };
        // The last visible authored group that contains the pointer is picked.
        groups
            .iter()
            .rposition(|group| scroll_candidate(group).is_some_and(|rect| rect.contains(point)))
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1)
    })
}

fn scroll_candidate(group: &Value) -> Option<Rect> {
    if group[0] != true {
        return None;
    }
    ScrollViewport::new(
        [group[1].as_f64()?, group[2].as_f64()?],
        [group[3].as_f64()?, group[4].as_f64()?],
        [false; 2],
    )
    .map(|viewport| viewport.rect)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_wheel(dx: f64, dy: f64, mode: u32, shift: u32, axes: u32) -> u32 {
    WHEEL.set([0.0; 2]);
    if !dx.is_finite() || !dy.is_finite() {
        return 0;
    }
    let vertical = axes & 2 != 0;
    let horizontal = axes & 1 != 0 && (shift != 0 || !vertical || (dy == 0.0 && dx != 0.0));
    if !horizontal && !vertical {
        return 0;
    }
    let raw = if horizontal && dx != 0.0 { dx } else { dy };
    let pixels_per_unit = match mode {
        1 => LINE_PIXELS,
        2 => SCENE_HEIGHT,
        _ => 1.0,
    };
    // World delta = clamp(-DOM delta in pixels / pixels per step, ±3) × world units per step.
    let steps =
        (-raw * pixels_per_unit / WHEEL_STEP_PIXELS).clamp(-WHEEL_STEP_LIMIT, WHEEL_STEP_LIMIT);
    let delta = steps * WORLD_UNITS_PER_STEP;
    if delta == 0.0 {
        return 0;
    }
    WHEEL.set(if horizontal {
        [delta, 0.0]
    } else {
        [0.0, delta]
    });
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
    let Some(current) = geometry.viewport.position([-x, y]) else {
        return 0;
    };
    let Some(view) = Viewport::show_all([SCENE_WIDTH, SCENE_HEIGHT], [0.0; 4]) else {
        return 0;
    };
    let [dx, dy] = WHEEL.get();
    if dx == 0.0 && dy == 0.0 {
        return 0;
    }
    // The editor stores world translation; the shared API takes an offset with inverted X.
    let Some(next) = geometry.viewport.wheel(current, view, [-dx, dy]) else {
        return 0;
    };
    let [next_x, next_y] = geometry
        .viewport
        .clamp(next, geometry.content.and_then(ContentBounds::rect))
        .offset();
    let next = [-next_x, next_y];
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
        content: None,
    }));
    u32::from(viewport.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_content_point(canvas_x: f64, canvas_y: f64) {
    let Some(mut geometry) = SCROLL.get() else {
        return;
    };
    let Some(point) = WORLD_TO_CANVAS
        .unproject([canvas_x, canvas_y])
        .filter(|point| point.iter().all(|axis| axis.is_finite()))
    else {
        return;
    };
    let bounds = geometry.content.get_or_insert(ContentBounds {
        min: point,
        max: point,
    });
    for (axis, coordinate) in point.into_iter().enumerate() {
        bounds.min[axis] = bounds.min[axis].min(coordinate);
        bounds.max[axis] = bounds.max[axis].max(coordinate);
    }
    SCROLL.set(Some(geometry));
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
pub extern "C" fn scroll_clip(index: usize) -> f64 {
    let clip = active_viewport().and_then(|group| {
        Viewport::show_all([SCENE_WIDTH, SCENE_HEIGHT], [0.0; 4])?.surface_clip(Some(group.rect))
    });
    clip.map_or(0.0, |clip| {
        let [left, top] = clip.origin;
        let [width, height] = clip.size;
        [left, top, width, height][index]
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_render_offset(x: f64, y: f64, axis: usize) -> f64 {
    let Some(position) = active_viewport().and_then(|view| view.position([-x, y])) else {
        return 0.0;
    };
    let [_, _, _, _, x, y] = position.move_content(Affine::IDENTITY).0;
    RASTER_TO_LOCAL.project([x, y])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_contains(x: f64, y: f64) -> u32 {
    u32::from(SCROLL.get().is_some_and(|geometry| {
        WORLD_TO_CANVAS
            .unproject([x, y])
            .is_some_and(|point| geometry.viewport.rect.contains(point))
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_clamp(x: f64, y: f64, axis: usize) -> f64 {
    let Some(geometry) = SCROLL.get() else {
        return 0.0;
    };
    // The editor stores world translation. SceneLogic scroll X uses the opposite sign.
    let Some(position) = geometry.viewport.position([-x, y]) else {
        return 0.0;
    };
    let [x, y] = geometry
        .viewport
        .clamp(position, geometry.content.and_then(ContentBounds::rect))
        .offset();
    let offset = [-x, y][axis];
    if offset == 0.0 { 0.0 } else { offset }
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_limit(axis: usize, upper: u32) -> f64 {
    // Clamping a finite extreme returns the corresponding endpoint of the range.
    let extreme = if upper == 0 { -f64::MAX } else { f64::MAX };
    match axis {
        0 => scroll_clamp(extreme, 0.0, 0),
        1 => scroll_clamp(0.0, extreme, 1),
        _ => 0.0,
    }
}
