use super::TICKS_PER_SECOND;

pub struct Playback {
    last_ms: f64,
    fraction: f64,
}

#[derive(Debug, PartialEq)]
pub enum PlaybackStep {
    Hold,
    Seek(f64),
    RewindAndStop,
}

impl Playback {
    pub const fn new(timestamp_ms: f64) -> Self {
        Self {
            last_ms: timestamp_ms,
            fraction: 0.0,
        }
    }

    pub fn advance(&mut self, now_ms: f64, tick: f64, end: f64) -> PlaybackStep {
        // Ticks = carried fraction + elapsed milliseconds * ticks per second / 1000.
        // The first animation callback can predate performance.now(). Keep floor semantics.
        self.fraction += (now_ms - self.last_ms) * TICKS_PER_SECOND as f64 / 1000.0;
        self.last_ms = now_ms;
        let step = self.fraction.floor();
        self.fraction -= step;
        let next = tick + step;
        if step == 0.0 || step.is_nan() {
            PlaybackStep::Hold
        } else if next > end {
            PlaybackStep::RewindAndStop
        } else {
            PlaybackStep::Seek(seek_tick(next, end))
        }
    }
}

pub fn seek_tick(tick: f64, end: f64) -> f64 {
    if tick.fract() != 0.0 || tick.abs() > crate::MAX_SAFE_COUNT as f64 {
        return 0.0;
    }
    tick.min(end).max(0.0)
}

pub fn track_tick(x: f64, left: f64, width: f64, end: f64) -> f64 {
    // Nearest tick = round(clamp((x - left) / width, 0, 1) * last tick).
    (((x - left) / width).clamp(0.0, 1.0) * end).round()
}

pub fn reaction_frame(elapsed: f64, duration: f64) -> f64 {
    // Missing or zero duration represents a single still. The final frame is inclusive.
    let length = if duration.is_nan() || duration == 0.0 {
        1.0
    } else {
        duration
    };
    // Reaction frame = min(ticks since the last marker, length - 1).
    elapsed.min(length - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_last_tick_before_rewinding() {
        let mut clock = Playback::new(0.0);
        assert_eq!(clock.advance(10.0, 0.0, 3.0), PlaybackStep::Hold);
        assert_eq!(clock.advance(50.0, 0.0, 3.0), PlaybackStep::Seek(3.0));
        assert_eq!(clock.advance(100.0, 3.0, 3.0), PlaybackStep::RewindAndStop);
        assert_eq!(track_tick(15.0, 10.0, 10.0, 3.0), 2.0);
        assert_eq!(seek_tick(1.5, 3.0), 0.0);
    }
}
