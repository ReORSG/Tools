use crate::preview_geometry::WORLD_TO_CANVAS;
use scene_logic::drawing::Rect;
use scene_logic::scroll::ScrollViewport;
use std::cell::Cell;

#[derive(Clone, Copy)]
struct ScrollGeometry {
    viewport: ScrollViewport,
    content: Option<Rect>,
}

thread_local! {
    static SCROLL: Cell<Option<ScrollGeometry>> = const { Cell::new(None) };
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
