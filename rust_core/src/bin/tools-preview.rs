#[cfg(target_arch = "wasm32")]
mod browser {
    use serde_json::json;
    use std::cell::RefCell;
    use tools_core::motion::{self, Playback, PlaybackStep};
    use tools_core::{dispatch, json as strict_json};

    thread_local! {
        static MOTION: RefCell<Playback> = const { RefCell::new(Playback::new(0.0)) };
        static FRAMES: RefCell<Vec<[f64;4]>> = const { RefCell::new(Vec::new()) };
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_motion_begin(timestamp_ms: f64) {
        MOTION.set(Playback::new(timestamp_ms));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_motion_tick(now_ms: f64, tick: f64, end: f64) -> f64 {
        // Only nonnegative finite ticks are displayable. No allocation on idle callbacks.
        match MOTION.with_borrow_mut(|clock| clock.advance(now_ms, tick, end)) {
            PlaybackStep::Hold => f64::NAN,
            PlaybackStep::RewindAndStop => -1.0,
            PlaybackStep::Seek(next) => next,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_motion_seek(tick: f64, end: f64) -> f64 {
        motion::seek_tick(tick, end)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_motion_track(x: f64, left: f64, width: f64, end: f64) -> f64 {
        motion::track_tick(x, left, width, end)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_motion_reaction(elapsed: f64, duration: f64) -> f64 {
        motion::reaction_frame(elapsed, duration)
    }

    /// One packed [x, y, width, height] per sprite, in the order shown by the viewer.
    #[unsafe(no_mangle)]
    pub extern "C" fn tools_atlas_frames(count: usize) -> *mut f64 {
        const MAX_FRAMES: usize = 100_000;
        if count > MAX_FRAMES {
            return std::ptr::null_mut();
        }
        FRAMES.with_borrow_mut(|frames| {
            frames.resize(count, [0.0; 4]);
            frames.as_mut_ptr().cast()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_atlas_hit(
        x: f64,
        y: f64,
        left: f64,
        top: f64,
        width: f64,
        height: f64,
        image_width: f64,
        image_height: f64,
    ) -> i32 {
        FRAMES.with_borrow(|frames| {
            tools_core::hit_frame(
                frames,
                [x, y],
                [left, top],
                [width, height],
                [image_width, image_height],
            )
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1)
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_input(length: usize) -> *mut u8 {
        if length > strict_json::MAX_JSON_BYTES {
            return std::ptr::null_mut();
        }
        INPUT.with_borrow_mut(|input| {
            input.resize(length, 0);
            input.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_invoke() -> usize {
        let result = INPUT.with_borrow(|input| {
            strict_json::parse(input, strict_json::MAX_JSON_BYTES)
                .and_then(|request| dispatch::invoke(&request))
        });
        let reply = match result {
            Ok(data) => json!({"ok":true,"data":data}),
            Err(error) => json!({"ok":false,"error":error}),
        };
        OUTPUT.with_borrow_mut(|output| {
            *output = serde_json::to_vec(&reply).unwrap_or_default();
            output.len()
        })
    }

    /// Search the host's display labels in order and return one byte per row.
    #[unsafe(no_mangle)]
    pub extern "C" fn tools_search() -> usize {
        INPUT.with_borrow(|input| {
            let Ok((query, labels)) = serde_json::from_slice::<(String, Vec<String>)>(input) else {
                return 0;
            };
            let query = tools_core::SearchQuery::browser(&query);
            OUTPUT.with_borrow_mut(|out| {
                out.clear();
                out.extend(
                    labels
                        .iter()
                        .map(|label| u8::from(query.matches_normalized(label))),
                );
                out.len()
            })
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_output() -> *const u8 {
        OUTPUT.with_borrow(|output| output.as_ptr())
    }
}

fn main() {}
