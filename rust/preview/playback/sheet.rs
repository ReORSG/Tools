use crate::animation_sheet::{BATCH_FRAMES, tile_crop};
use std::cell::Cell;

// The first frame is requested separately from the rest of the initial batch.
const LATER_SHEET_FRAMES: u32 = BATCH_FRAMES - 1;
thread_local! {
    static SHEET_CROP: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
    static REQUEST: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
    static PAGE: Cell<[[u32; 4]; BATCH_FRAMES as usize]> = const { Cell::new([[0; 4]; BATCH_FRAMES as usize]) };
}

// Both buffers are owned by this WASM instance. Copy before the next invocation.
#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_request(frame: u32, duration: f64) -> *const u32 {
    let duration = super::clock::preview_clip_duration(duration);
    let start = preview_sheet_start(frame);
    let count = preview_sheet_count(start, duration);
    let next = preview_sheet_prefetch(start, duration);
    REQUEST.set([start, count, next]);
    REQUEST.with(|slot| slot.as_ptr().cast())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_page(
    start: u32,
    count: u32,
    page_start: u32,
    page_count: u32,
    columns: u32,
    width: u32,
    height: u32,
) -> *const u32 {
    if !(1..=BATCH_FRAMES).contains(&count) {
        return std::ptr::null();
    }
    let mut crops = [[0; 4]; BATCH_FRAMES as usize];
    for index in 0..count {
        // Frame = sheet start + index. Zero width marks a tile absent from this page.
        crops[index as usize] = start
            .checked_add(index)
            .and_then(|frame| crop(frame, page_start, page_count, columns, width, height))
            .unwrap_or_default();
    }
    PAGE.set(crops);
    PAGE.with(|slot| slot.as_ptr().cast())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_start(frame: u32) -> u32 {
    if frame == 0 {
        return 0;
    }
    // Frame zero has its own sheet. Later sheets start at 1 + floor((frame - 1) / span) * span.
    1 + (frame - 1) / LATER_SHEET_FRAMES * LATER_SHEET_FRAMES
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_count(start: u32, duration: u32) -> u32 {
    if start == 0 {
        return 1;
    }
    // Count is the remaining frames from start, bounded by the later sheet capacity.
    duration.saturating_sub(start).clamp(1, LATER_SHEET_FRAMES)
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_prefetch(start: u32, duration: u32) -> u32 {
    // The next sheet starts at start + count. Only the first two sheets may
    // trigger another fetch. Zero is reserved for the initial frame.
    if start > 1 {
        return 0;
    }
    let next = start + preview_sheet_count(start, duration);
    if next < duration { next } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_crop(
    frame: u32,
    start: u32,
    count: u32,
    columns: u32,
    width: u32,
    height: u32,
) -> bool {
    let result = crop(frame, start, count, columns, width, height);
    SHEET_CROP.set(result.unwrap_or_default());
    result.is_some()
}

fn crop(
    frame: u32,
    start: u32,
    count: u32,
    columns: u32,
    width: u32,
    height: u32,
) -> Option<[u32; 4]> {
    let index = frame.checked_sub(start)?;
    if index >= count {
        return None;
    }
    tile_crop(index, columns, width, height)
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_crop_value(index: usize) -> u32 {
    SHEET_CROP.get()[index]
}
