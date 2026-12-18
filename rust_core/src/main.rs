#![forbid(unsafe_code)]
use serde_json::json;
use std::io::{Read, Write};
use tools_core::{dispatch, json as strict_json};
fn run() -> tools_core::Result<serde_json::Value> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take((strict_json::MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let v = strict_json::parse(&raw, strict_json::MAX_JSON_BYTES)?;
    dispatch::invoke(&v)
}
fn main() {
    let (response, status) = match run() {
        Ok(data) => (json!({"ok":true,"data":data}), 0),
        Err(e) => (json!({"ok":false,"error":e}), 2),
    };
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, &response).is_err()
        || out.write_all(b"\n").is_err()
        || out.flush().is_err()
    {
        std::process::exit(1);
    }
    std::process::exit(status);
}
