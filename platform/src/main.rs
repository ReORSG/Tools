use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use tools_platform::{gpu, invoke, number, path};

const HEADER_LIMIT: u64 = 64 * 1024;

fn read_request(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut header = String::new();
    if input.take(HEADER_LIMIT + 1).read_line(&mut header)? == 0 {
        return Ok(None);
    }
    if header.len() as u64 > HEADER_LIMIT || !header.ends_with('\n') {
        return Err(path::invalid("Invalid request header"));
    }
    serde_json::from_str(&header)
        .map(Some)
        .map_err(io::Error::other)
}

fn run() -> io::Result<(Value, Vec<u8>)> {
    let mut stdin = io::stdin().lock();
    let request =
        read_request(&mut stdin)?.ok_or_else(|| path::invalid("Invalid request header"))?;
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

fn hash_worker() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(request) = read_request(&mut input)? {
        if !matches!(request["operation"].as_str(), Some("hash" | "hash_batch")) {
            return Err(path::invalid("Invalid hash operation"));
        }
        respond(&mut output, invoke(&request, io::empty()))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--gpu-worker") => gpu_worker(),
        Some("--hash-worker") => hash_worker(),
        _ => respond(io::stdout().lock(), run()),
    }
}
