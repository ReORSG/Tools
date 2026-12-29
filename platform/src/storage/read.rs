use crate::path::{invalid, is_link, relative, resolve};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

pub const MAX_READ: usize = 32 * 1024 * 1024;

pub fn read_at(root: &Path, path: &str, limit: usize) -> io::Result<Vec<u8>> {
    if limit > MAX_READ {
        return Err(invalid("Read limit exceeds maximum"));
    }
    let target = resolve(root, path, true)?;
    let file = File::open(target)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(invalid("File exceeds read limit"));
    }
    let mut content = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut content)?;
    if content.len() > limit {
        return Err(invalid("File exceeds read limit"));
    }
    Ok(content)
}

pub fn digest(content: &[u8]) -> String {
    format!("{:x}", Sha256::digest(content))
}

pub(crate) fn same_revision(a: &fs::Metadata, b: &fs::Metadata) -> io::Result<bool> {
    let unchanged = a.len() == b.len() && a.modified()? == b.modified()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(unchanged
            && a.dev() == b.dev()
            && a.ino() == b.ino()
            && a.ctime() == b.ctime()
            && a.ctime_nsec() == b.ctime_nsec())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Ok(unchanged
            && a.creation_time() == b.creation_time()
            && a.file_attributes() == b.file_attributes())
    }
    #[cfg(not(any(unix, windows)))]
    Ok(unchanged)
}

/// Audio intentionally has no document-size cap, but must be the same file
/// throughout the read so a cached preview cannot advertise mixed contents.
pub fn read_audio_at(root: &Path, path: &str) -> io::Result<Vec<u8>> {
    let target = resolve(root, path, true)?;
    let mut file = File::open(target)?;
    let before = file.metadata()?;
    if !before.is_file() {
        return Err(invalid("Audio source is not a file"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    let current = fs::metadata(resolve(root, path, true)?)?;
    if !same_revision(&before, &after)? || !same_revision(&before, &current)? {
        return Err(invalid("Audio source changed during preview"));
    }
    Ok(bytes)
}

pub fn hash_at(root: &Path, path: &str) -> io::Result<String> {
    hash_observed(root, path, || Ok(()))
}

fn hash_observed(
    root: &Path,
    path: &str,
    after_read: impl FnOnce() -> io::Result<()>,
) -> io::Result<String> {
    hash_with_buffer(root, path, after_read, &mut vec![0; HASH_BUFFER_SIZE])
}

const HASH_BUFFER_SIZE: usize = 1024 * 1024;

#[derive(Default)]
pub struct HashReader {
    buffer: Vec<u8>,
}

impl HashReader {
    pub fn hash_at(&mut self, root: &Path, path: &str) -> io::Result<String> {
        self.buffer.resize(HASH_BUFFER_SIZE, 0);
        hash_with_buffer(root, path, || Ok(()), &mut self.buffer)
    }
}

fn hash_with_buffer(
    root: &Path,
    path: &str,
    after_read: impl FnOnce() -> io::Result<()>,
    buffer: &mut [u8],
) -> io::Result<String> {
    let target = resolve(root, path, true)?;
    let mut file = File::open(&target)?;
    let before = file.metadata()?;
    let mut hasher = Sha256::new();
    loop {
        let length = file.read(buffer)?;
        if length == 0 {
            break;
        }
        hasher.update(&buffer[..length]);
    }
    after_read()?;
    let after = file.metadata()?;
    let current = fs::metadata(resolve(root, path, true)?)?;
    if !same_revision(&before, &after)? || !same_revision(&before, &current)? {
        return Err(invalid(
            "\u{30cf}\u{30c3}\u{30b7}\u{30e5}\u{8a08}\u{7b97}\u{4e2d}\u{306b}\u{7d20}\u{6750}\u{304c}\u{5909}\u{66f4}\u{3055}\u{308c}\u{307e}\u{3057}\u{305f}",
        ));
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn list(
    root: &Path,
    suffixes: &[String],
    limit: usize,
    depth: usize,
) -> io::Result<Vec<Value>> {
    Ok(list_files(root, suffixes, limit, depth)?
        .into_iter()
        .map(|entry| json!({"path":entry.path,"size":entry.size}))
        .collect())
}

pub struct ListedFile {
    pub path: String,
    pub size: u64,
}

pub fn list_files(
    root: &Path,
    suffixes: &[String],
    limit: usize,
    depth: usize,
) -> io::Result<Vec<ListedFile>> {
    let root = root.canonicalize()?;
    let mut result = Vec::new();
    visit(&root, &root, suffixes, limit, depth, &mut result)?;
    Ok(result)
}

fn visit(
    root: &Path,
    folder: &Path,
    suffixes: &[String],
    limit: usize,
    depth: usize,
    result: &mut Vec<ListedFile>,
) -> io::Result<()> {
    if result.len() >= limit {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    let mut entries = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with('.') {
                return None;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).ok()?;
            (!is_link(&metadata)).then_some((path, name, metadata))
        })
        .collect::<Vec<_>>();
    entries.sort_by_cached_key(|(_, name, metadata)| {
        (!metadata.is_dir(), name.to_lowercase(), name.clone())
    });
    for (path, name, metadata) in entries {
        if result.len() >= limit {
            break;
        }
        if metadata.is_dir() {
            const SKIP: &[&str] = &[
                "node_modules",
                "__pycache__",
                ".git",
                "venv",
                "build",
                "dist",
                "scene_generated",
                ".scene_generated",
            ];
            if depth > 0 && !SKIP.contains(&name.to_lowercase().as_str()) {
                visit(root, &path, suffixes, limit, depth - 1, result)?;
            }
        } else if metadata.is_file() && metadata.len() <= MAX_READ as u64 {
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| format!(".{}", ext.to_lowercase()));
            if ext.is_some_and(|ext| suffixes.contains(&ext)) {
                result.push(ListedFile {
                    path: relative(root, &path)?,
                    size: metadata.len(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_content_changed_during_hash() {
        let root = std::env::temp_dir().join(format!("tools-hash-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("synthetic.bin");
        fs::write(&path, b"original contents").unwrap();
        let result = hash_observed(&root, "synthetic.bin", || fs::write(&path, b"changed"));
        assert!(result.is_err());
        assert_eq!(hash_at(&root, "synthetic.bin").unwrap(), digest(b"changed"));
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
