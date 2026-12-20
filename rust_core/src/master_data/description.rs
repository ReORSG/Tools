//! Japanese source-master description classifier; matches the legacy JS rule order.

mod abilities;
mod analysis;
mod rules;
mod skills;
mod tactics_text;
mod terms;

pub use abilities::ability;
pub use analysis::{analyze, analyze_batch};
pub use skills::skill;
pub use tactics_text::tactic;
