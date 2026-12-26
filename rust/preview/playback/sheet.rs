use std::cell::Cell;
const LATER_SHEET_FRAMES: u32 = 11;
thread_local! {
        static SHEET_CROP: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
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
    SHEET_CROP.set([0; 4]);
    let Some(index) = frame.checked_sub(start) else {
        return false;
    };
    if index >= count {
        return false;
    }
    let Some(crop) = crate::animation_sheet::tile_crop(index, columns, width, height) else {
        return false;
    };
    SHEET_CROP.set(crop);
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_sheet_crop_value(index: usize) -> u32 {
    SHEET_CROP.get()[index]
}
