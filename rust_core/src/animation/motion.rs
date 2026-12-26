//! Battle motion timing authoring, separate from Scene sprite/pose sampling.

mod playback;
mod preset;
mod preview;
mod stage;
mod timeline;

pub use playback::{reaction_frame, seek_tick, track_tick, Playback, PlaybackStep};
pub use preset::{effective_preset, merge_patch};
pub use preview::{preview_intervals, preview_marker_tick, preview_position, PreviewInterval};
pub use stage::{
    default_stage_parameters, parse_movement, stage_world_position, Movement, DEFAULT_ALLY_ORIGIN,
    DEFAULT_BASIS_X, DEFAULT_BASIS_Y, DEFAULT_ENEMY_ORIGIN, MAX_PROJECT_BYTES, MAX_STAGES,
    MAX_TICKS, TICKS_PER_SECOND,
};
pub(super) use stage::{MAX_SPEED, MAX_TARGET};
pub use timeline::{
    position_at_tick, relative_when_for_tick, resolve_timeline, Interval, Issue, Timeline,
};
