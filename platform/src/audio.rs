use crate::path::{invalid, resolve};
use crate::read::{digest, hash_at};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const DECODER: &str = "vgmstream-win64/vgmstream-cli.exe";
const DECODE_TIMEOUT: Duration = Duration::from_secs(45);
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct PreviewDir(PathBuf);
impl PreviewDir {
    fn new() -> io::Result<Self> {
        let base = std::env::temp_dir();
        for _ in 0..100 {
            let path = base.join(format!(
                "scene-audio-preview-{}-{}",
                std::process::id(),
                NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(invalid("Could not create audio preview directory"))
    }
}
impl Drop for PreviewDir {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("preview.wav"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn decode_hca(root: &Path, source: &Path) -> io::Result<Vec<u8>> {
    let decoder = resolve(root, DECODER, true).map_err(|_| {
        invalid("HCA試聴にはアプリ内のvgmstream-win64/vgmstream-cli.exeが必要です。")
    })?;
    let directory = PreviewDir::new()?;
    let output = directory.0.join("preview.wav");
    let mut command = Command::new(&decoder);
    command
        .arg("-i")
        .arg("-o")
        .arg(&output)
        .arg(source)
        .current_dir(
            decoder
                .parent()
                .ok_or_else(|| invalid("Invalid decoder path"))?,
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|_| {
        invalid("HCAのデコードに失敗しました。デコーダーと音源を確認してください。")
    })?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < DECODE_TIMEOUT => {
                thread::sleep(Duration::from_millis(25))
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match result {
                    Err(error) => error,
                    _ => invalid("HCAのデコードが制限時間を超えました。"),
                });
            }
        }
    };
    if !status.success() || !output.is_file() {
        return Err(invalid(
            "HCAのデコードに失敗しました。音源とデコーダーの対応形式を確認してください。",
        ));
    }
    let content = fs::read(output)?;
    if !content.starts_with(b"RIFF") || content.get(8..12) != Some(b"WAVE") {
        return Err(invalid("デコード結果がWAV形式ではありません。"));
    }
    Ok(content)
}

pub fn preview(
    root: &Path,
    path: &str,
    allow_hca: bool,
    known: &str,
) -> io::Result<(Value, Vec<u8>)> {
    let source = resolve(root, path, true)?;
    let extension = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match extension.as_str() {
        "wav" | "hca" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        _ => return Err(invalid("この音源形式は試聴できません。")),
    };
    let (hash, content) = if extension == "hca" {
        if !allow_hca {
            return Err(invalid(
                "HCA音声の試聴は、音声素材の画面で外部デコーダーの使用を許可してください。",
            ));
        }
        // The explicit packaged decoder must exist even when a previous preview is cached.
        resolve(root, DECODER, true).map_err(|_| {
            invalid("HCA試聴にはアプリ内のvgmstream-win64/vgmstream-cli.exeが必要です。")
        })?;
        let hash = hash_at(root, path)?;
        if hash == known {
            return Ok((json!({"sha256":hash}), Vec::new()));
        }
        let content = decode_hca(root, &source)?;
        if hash_at(root, path)? != hash {
            return Err(invalid("試聴準備中に音源が更新されました。"));
        }
        (hash, content)
    } else {
        // Audio previews have no document-read size cap in the existing contract.
        let content = fs::read(source)?;
        let hash = digest(&content);
        if hash == known {
            return Ok((json!({"sha256":hash}), Vec::new()));
        }
        (hash, content)
    };
    Ok((
        json!({"sha256":hash,"mime":mime,"size":content.len()}),
        content,
    ))
}
