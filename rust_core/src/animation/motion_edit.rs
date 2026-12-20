//! Pure motion/preset editing. IDs are supplied by the host, never generated from time.

mod fields;
pub(crate) use fields::{preview_change, Input};
mod commands;
mod export;
mod identity;
mod library;
mod presets;
mod preview;
mod schema;
mod sequence;
mod validation;

pub use commands::edit;
pub use export::{export_library, export_project};
pub use identity::new_project;
pub use preview::{preview_layout, preview_repair, summary};
pub use schema::{EVENTS, MOTIONS};
pub use validation::{validate_library, validate_project};
