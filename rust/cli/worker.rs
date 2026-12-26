//! Reuse the CLI dispatcher without retaining any Scene data between requests.
use super::{commands, input};
use std::io::{self, BufRead, Read, Write};

pub(super) fn run(mut reader: impl BufRead, mut writer: impl Write) -> io::Result<()> {
    loop {
        let mut header = String::new();
        if reader.by_ref().take(128).read_line(&mut header)? == 0 {
            return Ok(());
        }
        let (operation, length) = header
            .strip_suffix('\n')
            .and_then(|line| line.split_once(' '))
            .ok_or_else(|| io::Error::other("Invalid preview request header"))?;
        let length = length.parse::<usize>().map_err(io::Error::other)?;
        let limit = input::limit(Some(operation));
        if length > limit {
            return Err(io::Error::other("SceneLogic input size limit exceeded"));
        }
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes)?;
        let request = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        let (status, body) = match commands::dispatch(Some(operation), request, limit) {
            Ok(result) => ("ok", result),
            Err(error) => ("error", error),
        };
        writeln!(writer, "{status} {}", body.len())?;
        writer.write_all(body.as_bytes())?;
        writer.flush()?;
    }
}
