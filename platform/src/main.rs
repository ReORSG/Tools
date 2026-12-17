mod audio;
mod framebuffer;
mod path;
mod raster;
mod read;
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
        "framebuffer" => return framebuffer::readback(request, input),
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

fn main() -> io::Result<()> {
    let (header, data) = match run() {
        Ok((result, bytes)) => (json!({"ok":true,"data":result}), bytes),
        Err(error) => (json!({"ok":false,"error":error.to_string()}), Vec::new()),
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &header).map_err(io::Error::other)?;
    stdout.write_all(b"\n")?;
    stdout.write_all(&data)
}
