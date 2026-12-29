use crate::path::{invalid, resolve};
use crate::read::{digest, hash_at, read_audio_at, same_revision};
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

/// Metadata identity for in-memory audio previews. Checking it does not read
/// the audio or invoke the decoder.
pub struct AudioRevision {
    source: PathBuf,
    metadata: fs::Metadata,
    decoder: Option<(PathBuf, fs::Metadata)>,
}

impl AudioRevision {
    pub fn matches(&self, other: &Self) -> io::Result<bool> {
        if self.source != other.source || !same_revision(&self.metadata, &other.metadata)? {
            return Ok(false);
        }
        match (&self.decoder, &other.decoder) {
            (None, None) => Ok(true),
            (Some((path, metadata)), Some((other_path, other_metadata))) => {
                Ok(path == other_path && same_revision(metadata, other_metadata)?)
            }
            _ => Ok(false),
        }
    }

    pub fn source(&self) -> &Path {
        &self.source
    }
}

pub fn audio_revision(root: &Path, path: &str, allow_hca: bool) -> io::Result<AudioRevision> {
    let source = resolve(root, path, true)?;
    let metadata = fs::metadata(&source)?;
    let hca = source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("hca"));
    let decoder = if hca {
        if !allow_hca {
            return Err(invalid(
                "HCA preview requires permission to use the external decoder",
            ));
        }
        let path = decoder_path(root)?;
        let metadata = fs::metadata(&path)?;
        Some((path, metadata))
    } else {
        None
    };
    Ok(AudioRevision {
        source,
        metadata,
        decoder,
    })
}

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

fn decoder_path(root: &Path) -> io::Result<PathBuf> {
    resolve(root, DECODER, true)
        .map_err(|_| invalid("HCA試聴にはアプリ内のvgmstream-win64/vgmstream-cli.exeが必要です。"))
}

fn decode_hca(root: &Path, source: &Path) -> io::Result<Vec<u8>> {
    let decoder = decoder_path(root)?;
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
        decoder_path(root)?;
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
        let content = read_audio_at(root, path)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn pcm_wav() -> Vec<u8> {
        let mut wav = vec![];
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&40u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&32000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4u32.to_le_bytes());
        wav.extend_from_slice(&1000i16.to_le_bytes());
        wav.extend_from_slice(&(-1000i16).to_le_bytes());
        wav
    }

    #[test]
    fn native_audio_preview_preserves_pcm_bytes_and_cache_identity() {
        let directory = TestDir::new();
        let wav = pcm_wav();
        fs::write(directory.join("preview.wav"), &wav).unwrap();
        let (meta, bytes) = preview(&directory, "preview.wav", false, "").unwrap();
        assert_eq!(bytes, wav);
        assert_eq!(meta["mime"], "audio/wav");
        let (cached, bytes) = preview(
            &directory,
            "preview.wav",
            false,
            meta["sha256"].as_str().unwrap(),
        )
        .unwrap();
        assert!(bytes.is_empty());
        assert_eq!(cached["sha256"], meta["sha256"]);
        assert!(cached.get("mime").is_none());
    }

    fn hca_directory() -> TestDir {
        let directory = TestDir::new();
        fs::write(directory.join("effect.hca"), b"synthetic invalid HCA").unwrap();
        directory
    }

    #[test]
    fn hca_requires_explicit_consent_and_local_decoder() {
        let directory = hca_directory();
        let denied = preview(&directory, "effect.hca", false, "")
            .unwrap_err()
            .to_string();
        assert!(denied.contains("\u{8a31}\u{53ef}"));
        let missing = preview(&directory, "effect.hca", true, "")
            .unwrap_err()
            .to_string();
        assert!(missing.contains("vgmstream-cli.exe"));
        assert!(audio_revision(&directory, "effect.hca", false).is_err());
        assert!(audio_revision(&directory, "effect.hca", true).is_err());
    }

    #[test]
    fn hca_revision_tracks_decoder_changes_and_removal() {
        let directory = hca_directory();
        let decoder = directory.join(DECODER);
        fs::create_dir(decoder.parent().unwrap()).unwrap();
        fs::write(&decoder, b"synthetic decoder identity").unwrap();
        let revision = audio_revision(&directory, "effect.hca", true).unwrap();
        let same = audio_revision(&directory, "effect.hca", true).unwrap();
        assert!(revision.matches(&same).unwrap());
        assert!(audio_revision(&directory, "effect.hca", false).is_err());
        fs::write(&decoder, b"changed decoder identity").unwrap();
        let changed = audio_revision(&directory, "effect.hca", true).unwrap();
        assert!(!revision.matches(&changed).unwrap());
        fs::remove_file(&decoder).unwrap();
        assert!(audio_revision(&directory, "effect.hca", true).is_err());
    }
}
