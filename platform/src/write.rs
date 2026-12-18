use crate::path::{invalid, is_link, relative, resolve};
use crate::read::{MAX_READ, digest, read_at};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_WRITE: usize = 12 * 1024 * 1024;
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Temporary(pub(crate) PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn create_temp(parent: &Path, content: &[u8]) -> io::Result<Temporary> {
    for _ in 0..100 {
        let path = parent.join(format!(
            ".tools-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let temporary = Temporary(path);
                file.write_all(content)?;
                file.sync_all()?;
                if digest(&fs::read(&temporary.0)?) != digest(content) {
                    return Err(invalid("Temporary file integrity check failed"));
                }
                return Ok(temporary);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(invalid("Could not create temporary file"))
}

/// Create and verify a new file before publishing it without overwriting a destination.
pub fn publish_new_file(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("Missing destination directory"))?
        .canonicalize()?;
    if parent.components().any(|part| {
        part.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(".git")
    }) {
        return Err(invalid("Git management directory is reserved"));
    }
    let target = parent.join(
        destination
            .file_name()
            .ok_or_else(|| invalid("Missing destination filename"))?,
    );
    if fs::symlink_metadata(&target).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Destination already exists",
        ));
    }
    let temporary = create_temp(&parent, &[])?;
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&temporary.0)?;
    write(&mut file)?;
    file.sync_all()?;
    drop(file);
    fs::hard_link(&temporary.0, &target)?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub(crate) fn lock_directory(parent: &Path) -> io::Result<File> {
    let path = parent.join(".tools-storage.lock");
    if fs::symlink_metadata(&path).is_ok_and(|metadata| is_link(&metadata) || !metadata.is_file()) {
        return Err(invalid("Invalid storage lock"));
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.lock()?;
    Ok(lock)
}

/// Coordinate Quest batches with single-file Quest, route and draft writes even
/// when a destination subdirectory has not been created yet.
pub(crate) fn quest_root_lock(root: &Path, create: bool) -> io::Result<Option<File>> {
    let anchor = resolve(root, "out/.anchor", false)?;
    let folder = anchor.parent().expect("out directory");
    if create {
        fs::create_dir_all(folder)?;
        resolve(root, "out/.anchor", false)?;
    }
    if folder.is_dir() {
        lock_directory(folder).map(Some)
    } else {
        Ok(None)
    }
}

/// Hold the workspace output lock while validating and modifying the Scene catalogue.
pub fn lock_scene_catalogue(root: &Path) -> io::Result<File> {
    quest_root_lock(root, true)?.ok_or_else(|| invalid("Missing output directory"))
}

fn quest_scope_lock(root: &Path, path: &str) -> io::Result<Option<File>> {
    if path.starts_with("out/quest/")
        || path == "out/data/quest/quest_routes.json"
        || path == "out/.development_tool_suite/quest_titles.json"
        || path.starts_with("out/.development_tool_suite/drafts/quest_")
    {
        quest_root_lock(root, true)
    } else if path.starts_with(".development_tool_suite/drafts/quest_") {
        lock_directory(root).map(Some)
    } else {
        Ok(None)
    }
}

pub(crate) fn existing(root: &Path, path: &str) -> io::Result<Option<Vec<u8>>> {
    let target = resolve(root, path, false)?;
    match fs::symlink_metadata(target) {
        Ok(metadata) if metadata.is_file() => read_at(root, path, MAX_READ).map(Some),
        Ok(_) => Err(invalid("Destination is not a file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn backup(parent: &Path, target: &Path, stamp: &str, content: &[u8]) -> io::Result<PathBuf> {
    if stamp.len() != 15
        || !stamp.bytes().enumerate().all(|(i, b)| {
            if i == 8 {
                b == b'_'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(invalid("Invalid backup timestamp"));
    }
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("Invalid filename"))?;
    let temporary = create_temp(parent, content)?;
    for number in 0..100 {
        let candidate = parent.join(format!("{name}.{stamp}.{number:02}.bak"));
        match fs::hard_link(&temporary.0, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(invalid("Could not allocate backup filename"))
}

pub enum WritePolicy<'a> {
    Authored {
        expected: Option<&'a str>,
        overwrite: bool,
    },
    Recovery,
}

/// Caller holds the destination directory lock for the whole transaction.
pub(crate) fn replace_checked(
    root: &Path,
    path: &str,
    content: Option<&[u8]>,
    expected: Option<&str>,
) -> io::Result<()> {
    let target = resolve(root, path, false)?;
    let parent = target
        .parent()
        .ok_or_else(|| invalid("Invalid destination"))?;
    let check = || -> io::Result<()> {
        if existing(root, path)?.as_deref().map(digest).as_deref() != expected {
            return Err(invalid("File changed during Quest transaction"));
        }
        Ok(())
    };
    check()?;
    match content {
        Some(bytes) => {
            if bytes.len() > MAX_WRITE {
                return Err(invalid("Content exceeds write limit"));
            }
            let temporary = create_temp(parent, bytes)?;
            check()?;
            if expected.is_some() {
                fs::rename(&temporary.0, &target)?;
            } else {
                fs::hard_link(&temporary.0, &target)?;
            }
        }
        None if expected.is_some() => {
            fs::remove_file(&target)?;
        }
        None => {}
    }
    Ok(())
}

pub fn atomic_write(
    root: &Path,
    path: &str,
    content: &[u8],
    policy: WritePolicy<'_>,
) -> io::Result<Value> {
    if content.len() > MAX_WRITE {
        return Err(invalid("Content exceeds write limit"));
    }
    let root = root.canonicalize()?;
    let _quest_lock = quest_scope_lock(&root, path)?;
    let target = resolve(&root, path, false)?;
    let parent = target
        .parent()
        .ok_or_else(|| invalid("Invalid destination"))?;
    fs::create_dir_all(parent)?;
    resolve(&root, path, false)?;
    // The OS releases the file lock when the process exits, including after a crash.
    let _lock = lock_directory(parent)?;
    let old = existing(&root, path)?;
    if let WritePolicy::Authored {
        expected,
        overwrite,
        ..
    } = &policy
    {
        match &old {
            Some(_) if !*overwrite => {
                return Err(invalid("既存ファイルがあります。上書き確認が必要です。"));
            }
            Some(bytes) if *expected != Some(digest(bytes).as_str()) => {
                return Err(invalid(
                    "外部で変更されたファイルです。再読込後に保存してください。",
                ));
            }
            None if expected.is_some() => {
                return Err(invalid(
                    "元ファイルが見つかりません。保存先を確認してください。",
                ));
            }
            _ => {}
        }
    }
    let temporary = create_temp(parent, content)?;
    if existing(&root, path)? != old {
        return Err(invalid(
            "外部で変更されたファイルです。再読込後に保存してください。",
        ));
    }
    if old.is_some() {
        fs::rename(&temporary.0, &target)?;
    } else {
        // Publish without replacing a file created by an independent writer.
        fs::hard_link(&temporary.0, &target)?;
    }
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(json!({"path":path,"sha256":digest(content),"backup":null}))
}

pub fn remove_recovery(root: &Path, path: &str) -> io::Result<()> {
    let _quest_lock = quest_scope_lock(root, path)?;
    let target = resolve(root, path, false)?;
    let parent = target
        .parent()
        .ok_or_else(|| invalid("Invalid destination"))?;
    if !parent.is_dir() {
        return Ok(());
    }
    let _lock = lock_directory(parent)?;
    let target = resolve(root, path, false)?;
    match fs::remove_file(target) {
        Ok(()) => {
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Relocate an authored Scene while preserving its old revision and refusing an occupied destination.
pub fn rename_scene(
    root: &Path,
    source: &str,
    destination: &str,
    content: &[u8],
    expected: &str,
    stamp: &str,
) -> io::Result<Value> {
    let valid = |file: &str| {
        file.strip_prefix("out/scene/").is_some_and(|name| {
            name.ends_with(".json")
                && name
                    .split('/')
                    .all(|part| !part.is_empty() && !part.starts_with('.'))
        })
    };
    if !valid(source) || !valid(destination) || source == destination || content.len() > MAX_WRITE {
        return Err(invalid("Invalid Scene rename"));
    }
    let root = root.canonicalize()?;
    let original = resolve(&root, source, true)?;
    let target = resolve(&root, destination, false)?;
    let parent = original
        .parent()
        .ok_or_else(|| invalid("Invalid Scene parent"))?;
    let target_parent = target
        .parent()
        .ok_or_else(|| invalid("Invalid Scene destination parent"))?;
    fs::create_dir_all(target_parent)?;
    resolve(&root, destination, false)?;
    let mut parents = vec![parent, target_parent];
    parents.sort_unstable();
    parents.dedup();
    let _locks = parents
        .into_iter()
        .map(lock_directory)
        .collect::<io::Result<Vec<_>>>()?;
    let old = existing(&root, source)?.ok_or_else(|| invalid("Original Scene missing"))?;
    if digest(&old) != expected {
        return Err(invalid("Original Scene changed externally"));
    }
    if existing(&root, destination)?.is_some() {
        return Err(invalid("Scene destination already exists"));
    }
    let backup_path = backup(parent, &original, stamp, &old)?;
    let new_hash = digest(content);
    replace_checked(&root, destination, Some(content), None)?;
    if let Err(error) = replace_checked(&root, source, None, Some(expected)) {
        if let Err(rollback) = replace_checked(&root, destination, None, Some(&new_hash)) {
            return Err(io::Error::other(format!(
                "Scene rename failed: {error}; rollback failed: {rollback}"
            )));
        }
        return Err(error);
    }
    #[cfg(unix)]
    {
        File::open(parent)?.sync_all()?;
        if target_parent != parent {
            File::open(target_parent)?.sync_all()?;
        }
    }
    debug_assert!(target.is_file());
    Ok(
        json!({"path":destination,"sha256":new_hash,"backup":relative(&root,&backup_path)?,"renamed_from":source}),
    )
}
