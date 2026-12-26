use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub fn is_link(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn validate_component(part: &str) -> io::Result<()> {
    if part == ".." || part.eq_ignore_ascii_case(".git") || part.contains(['\\', ':', '\0']) {
        return Err(invalid("Invalid or reserved relative path"));
    }
    if part.eq_ignore_ascii_case(".tools-storage.lock") {
        return Err(invalid("Reserved storage lock path"));
    }
    #[cfg(windows)]
    {
        let name = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&name.as_str())
            || ["COM", "LPT"].iter().any(|prefix| {
                name.strip_prefix(prefix).is_some_and(|n| {
                    [
                        "1", "2", "3", "4", "5", "6", "7", "8", "9", "\u{b9}", "\u{b2}", "\u{b3}",
                    ]
                    .contains(&n)
                })
            });
        if device || part.ends_with(['.', ' ']) {
            return Err(invalid("Invalid Windows path component"));
        }
    }
    Ok(())
}

pub fn resolve(root: &Path, relative: &str, must_exist: bool) -> io::Result<PathBuf> {
    if relative.is_empty() || relative.starts_with('/') || relative.contains(['\\', ':', '\0']) {
        return Err(invalid("A relative path is required"));
    }
    let root = root.canonicalize()?;
    if !root.is_dir() {
        return Err(invalid("Root must be a directory"));
    }
    let mut path = root.clone();
    for part in relative
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
    {
        validate_component(part)?;
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if is_link(&metadata) => {
                return Err(invalid("Symlink or reparse point is not allowed"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    if path == root || !path.starts_with(&root) {
        return Err(invalid("Path escapes the root"));
    }
    if must_exist && !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "File not found"));
    }
    Ok(path)
}

pub fn relative(root: &Path, path: &Path) -> io::Result<String> {
    let path = path
        .strip_prefix(root)
        .map_err(|_| invalid("Path escapes the root"))?;
    path.components()
        .map(|part| {
            part.as_os_str()
                .to_str()
                .ok_or_else(|| invalid("Path is not UTF-8"))
        })
        .collect::<io::Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}
