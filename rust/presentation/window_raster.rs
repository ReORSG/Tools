use scene_logic::uv::{PixelRect, TextureSize};
use scene_logic::window::Patch;

pub struct RasterPatch {
    pub crop: PixelRect,
    pub origin: [u32; 2],
    pub size: [u32; 2],
    pub repeat: [bool; 2],
}

impl RasterPatch {
    pub fn from_plan(patch: Patch, texture: TextureSize) -> Option<Self> {
        Some(Self {
            crop: patch.uv.pixels(texture)?,
            origin: patch.origin,
            size: patch.size,
            repeat: patch.repetitions.map(|count| count != 1.0),
        })
    }
}
