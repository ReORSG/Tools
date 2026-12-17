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
    if !file.metadata()?.is_file() || file.metadata()?.len() > limit as u64 {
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

pub fn hash_at(root: &Path, path: &str) -> io::Result<String> {
    let target = resolve(root, path, true)?;
    let mut file = File::open(&target)?;
    let before = file.metadata()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let length = file.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        hasher.update(&buffer[..length]);
    }
    let after = file.metadata()?;
    let current = fs::metadata(resolve(root, path, true)?)?;
    if before.len() != after.len()
        || before.modified()? != after.modified()?
        || before.len() != current.len()
        || before.modified()? != current.modified()?
    {
        return Err(invalid("File changed while hashing"));
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn list(
    root: &Path,
    suffixes: &[String],
    limit: usize,
    depth: usize,
) -> io::Result<Vec<Value>> {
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
    result: &mut Vec<Value>,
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
            let metadata = fs::symlink_metadata(entry.path()).ok()?;
            let name = entry.file_name().to_str()?.to_owned();
            (!name.starts_with('.') && !is_link(&metadata)).then_some((
                entry.path(),
                name,
                metadata,
            ))
        })
        .collect::<Vec<_>>();
    entries
        .sort_by_key(|(_, name, metadata)| (!metadata.is_dir(), name.to_lowercase(), name.clone()));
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
                result.push(json!({"path":relative(root,&path)?,"size":metadata.len()}));
            }
        }
    }
    Ok(())
}
