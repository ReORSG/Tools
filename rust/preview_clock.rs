#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor_camera.rs"]
mod editor_camera;
#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor_snap.rs"]
mod editor_snap;
#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor_transform.rs"]
mod editor_transform;
#[cfg(target_arch = "wasm32")]
mod preview_audio;

#[cfg(target_arch = "wasm32")]
mod animation_sheet;

#[cfg(target_arch = "wasm32")]
mod preview_button_edit;

#[cfg(target_arch = "wasm32")]
mod audio_policy;

#[cfg(target_arch = "wasm32")]
mod isometric;

#[cfg(target_arch = "wasm32")]
mod preview_geometry;

#[cfg(target_arch = "wasm32")]
mod preview_transform;

#[cfg(target_arch = "wasm32")]
mod preview_isometric;

#[cfg(target_arch = "wasm32")]
mod preview_input;

#[cfg(target_arch = "wasm32")]
mod preview_layout;

#[cfg(target_arch = "wasm32")]
mod preview_scroll;

#[cfg(target_arch = "wasm32")]
mod preview_snap;
#[cfg(target_arch = "wasm32")]
mod scroll_policy;

#[cfg(target_arch = "wasm32")]
mod preview_toggle;

#[cfg(target_arch = "wasm32")]
mod preview_transition;
#[cfg(target_arch = "wasm32")]
mod preview_uv;
#[cfg(target_arch = "wasm32")]
mod preview_window;

#[cfg(target_arch = "wasm32")]
mod window_raster;

#[cfg(target_arch = "wasm32")]
mod preview_visibility;

#[cfg(target_arch = "wasm32")]
#[path = "preview_text.rs"]
mod preview_text;

#[cfg(target_arch = "wasm32")]
mod text_label;

#[cfg(target_arch = "wasm32")]
mod browser {
    use scene_logic::animation::{
        ARMATURE_FPS, AnimationClock, HiddenPlayback, frame_at, logical_frame,
    };
    use std::cell::{Cell, RefCell};

    const PREVIEW: &str = "preview";
    const LATER_SHEET_FRAMES: u32 = 11;

    struct PreviewClock {
        clock: AnimationClock,
        origin_frame: f64,
    }

    thread_local! {
        static PREVIEW_CLOCK: RefCell<PreviewClock> = RefCell::new(PreviewClock {
            clock: AnimationClock::new(HiddenPlayback::Continue),
            origin_frame: 0.0,
        });
        static SHEET_CROP: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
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
        let Some(crop) = super::animation_sheet::tile_crop(index, columns, width, height) else {
            return false;
        };
        SHEET_CROP.set(crop);
        true
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn preview_sheet_crop_value(index: usize) -> u32 {
        SHEET_CROP.get()[index]
    }
}

fn main() {}
