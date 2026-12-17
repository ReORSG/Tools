mod affine;
mod audio;
mod blend;
mod codec;
mod font;
#[cfg(test)]
mod font_tests;
mod framebuffer;
mod gpu;
mod path;
mod quest_store;
mod raster;
#[cfg(test)]
mod raster_tests;
mod read;
mod resize;
mod write;

use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

const HEADER_LIMIT: u64 = 64 * 1024;

fn text<'a>(value: &'a Value, key: &str) -> io::Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| path::invalid("Missing string parameter"))
}
fn number(value: &Value, key: &str) -> io::Result<usize> {
    value[key]
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| path::invalid("Invalid integer parameter"))
}

fn invoke(request: &Value, input: impl Read) -> io::Result<(Value, Vec<u8>)> {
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
            let hashes = paths
                .iter()
                .map(|path| read::hash_at(root, path))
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
                    stamp: text(request, "stamp")?,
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

fn run() -> io::Result<(Value, Vec<u8>)> {
    let mut stdin = io::stdin().lock();
    let mut header = String::new();
    stdin
        .by_ref()
        .take(HEADER_LIMIT + 1)
        .read_line(&mut header)?;
    if header.len() as u64 > HEADER_LIMIT || !header.ends_with('\n') {
        return Err(path::invalid("Invalid request header"));
    }
    let request = serde_json::from_str(&header).map_err(io::Error::other)?;
    invoke(&request, stdin)
}

fn respond(mut output: impl Write, result: io::Result<(Value, Vec<u8>)>) -> io::Result<()> {
    let (header, data) = match result {
        Ok((result, bytes)) => (json!({"ok":true,"data":result}), bytes),
        Err(error) => (json!({"ok":false,"error":error.to_string()}), Vec::new()),
    };
    serde_json::to_writer(&mut output, &header).map_err(io::Error::other)?;
    output.write_all(b"\n")?;
    output.write_all(&data)?;
    output.flush()
}

fn gpu_worker() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut renderer = None;
    loop {
        let mut header = String::new();
        if input
            .by_ref()
            .take(HEADER_LIMIT + 1)
            .read_line(&mut header)?
            == 0
        {
            return Ok(());
        }
        if header.len() as u64 > HEADER_LIMIT || !header.ends_with('\n') {
            return Err(path::invalid("Invalid GPU request header"));
        }
        let request: Value = serde_json::from_str(&header).map_err(io::Error::other)?;
        let size = number(&request, "content_size")?;
        if size > 100 * 1024 * 1024 {
            return Err(path::invalid("GPU request exceeds limit"));
        }
        let mut content = vec![0; size];
        input.read_exact(&mut content)?;
        let result = (|| {
            if renderer.is_none() {
                renderer = Some(gpu::Renderer::new()?);
            }
            gpu::render_with(
                renderer.as_mut().expect("renderer initialized"),
                &request,
                content.as_slice(),
            )
        })();
        respond(&mut output, result)?;
    }
}

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--gpu-worker") {
        return gpu_worker();
    }
    respond(io::stdout().lock(), run())
}
