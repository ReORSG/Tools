#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor/editor_camera.rs"]
mod editor_camera;
#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor/editor_snap.rs"]
mod editor_snap;
#[cfg(target_arch = "wasm32")]
#[path = "../rust_core/src/editor/editor_transform.rs"]
mod editor_transform;
#[cfg(target_arch = "wasm32")]
mod preview;
#[cfg(any(target_arch = "wasm32", test))]
#[path = "documents/scene_files.rs"]
mod scene_files;

#[cfg(target_arch = "wasm32")]
mod presentation;

#[cfg(target_arch = "wasm32")]
use presentation::*;

fn main() {}
