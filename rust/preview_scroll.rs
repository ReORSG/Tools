use crate::preview_geometry::WORLD_TO_CANVAS;
use scene_logic::drawing::Rect;
use scene_logic::geometry::SCENE_HEIGHT;
use scene_logic::scroll::ScrollViewport;
use std::cell::Cell;

const LINE_PIXELS: f64 = 16.0;
const WHEEL_STEP_PIXELS: f64 = 120.0;
const WHEEL_STEP_LIMIT: f64 = 3.0;
const WORLD_UNITS_PER_STEP: f64 = 56.0;

#[derive(Clone, Copy)]
struct ScrollGeometry {
    viewport: ScrollViewport,
    content: Option<Rect>,
}

thread_local! {
    static SCROLL: Cell<Option<ScrollGeometry>> = const { Cell::new(None) };
    static WHEEL: Cell<[f64; 2]> = const { Cell::new([0.0; 2]) };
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
pub extern "C" fn scroll_geometry(x: f64, y: f64, width: f64, height: f64, axes: u32) -> u32 {
    let viewport = ScrollViewport::new([x, y], [width, height], [axes & 1 != 0, axes & 2 != 0]);
    SCROLL.set(viewport.map(|viewport| ScrollGeometry {
        viewport,
        content: None,
    }));
    u32::from(viewport.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_set_content(left: f64, bottom: f64, right: f64, top: f64) {
    if let Some(mut geometry) = SCROLL.get() {
        let size = [right - left, top - bottom];
        geometry.content = ([left, bottom].into_iter().all(f64::is_finite)
            && size.into_iter().all(|axis| axis.is_finite() && axis >= 0.0))
        .then_some(Rect {
            origin: [left, bottom],
            size,
        });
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
    let [x, y] = geometry.viewport.clamp(position, geometry.content).offset();
    let offset = [-x, y][axis];
    if offset == 0.0 { 0.0 } else { offset }
}
