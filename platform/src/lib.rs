mod render;
mod storage;
#[cfg(test)]
mod test_support;
use render::affine;
mod audio;
pub use audio::{AudioRevision, audio_revision};
use render::blend;
use render::codec;
use render::font;
use render::framebuffer;
pub use render::gpu;
use render::raster;
use render::resize;
pub use storage::path;
use storage::quest_store;
pub use storage::read;
use storage::scene_rename;
pub use storage::write;

use serde_json::{Value, json};
use std::io::{self, Read};
use std::path::Path;

fn text<'a>(value: &'a Value, key: &str) -> io::Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| path::invalid("Missing string parameter"))
}
pub fn number(value: &Value, key: &str) -> io::Result<usize> {
    value[key]
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| path::invalid("Invalid integer parameter"))
}

pub fn invoke(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
    let root = Path::new(text(request, "root")?);
    let result = match text(request, "operation")? {
        "quest_index" => quest_store::index(root)?,
        "quest_create" => quest_store::create(root, request, input)?,
        "quest_title" => quest_store::title(root, request)?,
        "quest_reorder" => {
            let mut body = Vec::new();
            input.take(16 * 1024 * 1024 + 1).read_to_end(&mut body)?;
            if body.len() > 16 * 1024 * 1024 {
                return Err(path::invalid("Quest reorder request exceeds limit"));
            }
            let request = serde_json::from_slice(&body).map_err(io::Error::other)?;
            quest_store::reorder(root, &request)?
        }
        "font" => return font::render(request, input),
        "gpu" => return gpu::render(request, input),
        "framebuffer" => return framebuffer::readback(request, input),
        "sprite_raster" => return affine::sprite(request, input),
        "affine" => return affine::transform(request, input),
        "resize" => return resize::resize(request, input),
        "blend" => return blend::blend(request, input),
        "image_decode" => return codec::decode(request, input),
        "image_encode" => return codec::encode(request, input),
        "atlas" => return raster::restore_atlas(request, input),
        "raster" => return raster::render(request, input),
        "audio" => {
            return audio::preview(
                root,
                text(request, "path")?,
                request["allow_hca"].as_bool().unwrap_or(false),
                text(request, "known_sha256")?,
            );
        }
        "read" => {
            let bytes = read::read_at(root, text(request, "path")?, number(request, "limit")?)?;
            return Ok((json!({"size":bytes.len()}), bytes));
        }
        "list" => {
            let suffixes: Vec<String> =
                serde_json::from_value(request["suffixes"].clone()).map_err(io::Error::other)?;
            json!(read::list(
                root,
                &suffixes,
                number(request, "limit")?,
                number(request, "depth")?
            )?)
        }
        "hash_batch" => {
            let paths: Vec<String> =
                serde_json::from_value(request["paths"].clone()).map_err(io::Error::other)?;
            let mut reader = read::HashReader::default();
            let hashes = paths
                .iter()
                .map(|path| reader.hash_at(root, path))
                .collect::<io::Result<Vec<_>>>()?;
            json!(hashes)
        }
        "hash" => json!(read::hash_at(root, text(request, "path")?)?),
        "write" | "replace" => {
            let mut content = Vec::new();
            input
                .take(write::MAX_WRITE as u64 + 1)
                .read_to_end(&mut content)?;
            let policy = if request["operation"] == "write" {
                write::WritePolicy::Authored {
                    expected: request["expected_hash"].as_str(),
                    overwrite: request["overwrite"].as_bool().unwrap_or(false),
                }
            } else {
                write::WritePolicy::Recovery
            };
            write::atomic_write(root, text(request, "path")?, &content, policy)?
        }
        "delete_recovery" => {
            write::remove_recovery(root, text(request, "path")?)?;
            json!({"removed":true})
        }
        _ => return Err(path::invalid("Unsupported storage operation")),
    };
    Ok((result, Vec::new()))
}
