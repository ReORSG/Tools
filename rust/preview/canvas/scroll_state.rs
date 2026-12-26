use scene_logic::drawing::{ContentBounds, Rect};
use scene_logic::scroll::{ScrollPosition, ScrollViewport};
use std::cell::Cell;
#[derive(Clone, Copy)]
pub(super) struct ScrollGeometry {
    pub(super) viewport: ScrollViewport,
    pub(super) clip: Option<Rect>,
    pub(super) content: ContentBounds,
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
    pub(super) static SCROLL: Cell<Option<ScrollGeometry>> = const { Cell::new(None) };
}
