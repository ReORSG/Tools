//! Quest generator: editor-only deterministic draws, never runtime battle/gacha.
//! CPython 3.x MT19937 integer-seed / getrandbits / randbelow / sample algorithm.

mod batch;
mod configuration;
mod generation;
mod sampling;

pub use batch::plan;
pub use configuration::{prepare, validate_conditions, Config, DropRule};
pub use generation::{generate, generate_all};
