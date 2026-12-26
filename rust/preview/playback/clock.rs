use scene_logic::animation::{
    ARMATURE_FPS, AnimationClock, HiddenPlayback, frame_at, logical_frame,
};
use std::cell::RefCell;

const PREVIEW: &str = "preview";

struct PreviewClock {
    clock: AnimationClock,
    origin_frame: f64,
}

thread_local! {
    static PREVIEW_CLOCK: RefCell<PreviewClock> = RefCell::new(PreviewClock {
        clock: AnimationClock::new(HiddenPlayback::Continue),
        origin_frame: 0.0,
    });

}

#[unsafe(no_mangle)]
pub extern "C" fn preview_seek(timestamp_ms: f64, frame: f64) {
    PREVIEW_CLOCK.with_borrow_mut(|preview| {
        preview.clock.reset();
        preview.origin_frame = frame;
        preview
            .clock
            .set_visible(PREVIEW, true, timestamp_ms)
            .expect("invalid preview start");
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_foreground(timestamp_ms: f64, foreground: u32) {
    PREVIEW_CLOCK.with_borrow_mut(|preview| {
        preview
            .clock
            .set_foreground(foreground != 0, timestamp_ms)
            .expect("invalid preview timestamp");
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_frame(timestamp_ms: f64) -> f64 {
    PREVIEW_CLOCK.with_borrow_mut(|preview| {
        let sample = preview
            .clock
            .sample(PREVIEW, timestamp_ms)
            .expect("invalid preview timestamp")
            .expect("preview clock has not started");
        // The editor clock has no clip boundary. Its consumers apply clip
        // looping and holding after adding the elapsed ticks to the seek position.
        let ticks = logical_frame(sample.seconds, ARMATURE_FPS, f64::MAX, false)
            .expect("invalid preview elapsed time");
        preview.origin_frame + ticks
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn clip_frame(ticks: f64, fps: f64, duration: u32, looping: u32) -> f64 {
    // Clip frame = floor(preview ticks * clip rate / preview rate).
    f64::from(clip_index(ticks * fps / ARMATURE_FPS, duration, looping))
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_clip_duration(duration: f64) -> u32 {
    if duration.is_nan() {
        return 1;
    }
    duration.clamp(1.0, f64::from(u32::MAX)) as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_placement_frame(
    now: f64,
    epoch: f64,
    fps: f64,
    duration: f64,
    looping: u32,
) -> f64 {
    // Each placement starts at its first ready frame: elapsed ticks = max(now - epoch, 0).
    clip_frame(
        (now - epoch).max(0.0),
        fps,
        preview_clip_duration(duration),
        looping,
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_placement_changed(
    previous: f64,
    current: f64,
    epoch: f64,
    fps: f64,
    duration: f64,
    looping: u32,
) -> bool {
    let frame = |ticks| preview_placement_frame(ticks, epoch, fps, duration, looping);
    frame(previous) != frame(current)
}

#[unsafe(no_mangle)]
pub extern "C" fn clip_index(frame: f64, duration: u32, looping: u32) -> u32 {
    frame_at(frame, 1.0, duration, looping != 0).expect("invalid preview clip")
}

#[unsafe(no_mangle)]
pub extern "C" fn next_clip_index(current: f64, duration: u32, looping: u32) -> f64 {
    let next = current + 1.0;
    if looping == 0 && next >= f64::from(duration) {
        return f64::NAN;
    }
    frame_at(next, 1.0, duration, looping != 0).map_or(f64::NAN, f64::from)
}
