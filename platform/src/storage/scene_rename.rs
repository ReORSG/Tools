use crate::{
    path::{invalid, relative, resolve},
    read::digest,
    write::{self, MAX_WRITE},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

const JOURNAL: &str = "out/.development_tool_suite/scene_rename_pending.json";

pub struct SceneRewrite {
    pub path: String,
    pub expected: String,
    pub content: Vec<u8>,
}

struct Change<'a> {
    path: &'a str,
    expected: Option<&'a str>,
    content: Option<&'a [u8]>,
}

fn valid_scene(file: &str) -> bool {
    file.strip_prefix("out/scene/").is_some_and(|name| {
        name.ends_with(".json")
            && name.rsplit('/').next() != Some("scene_index.json")
            && name
                .split('/')
                .all(|part| !part.is_empty() && !part.starts_with('.'))
    })
}

fn parent(root: &Path, file: &str) -> io::Result<PathBuf> {
    resolve(root, file, false)?
        .parent()
        .map(Path::to_owned)
        .ok_or_else(|| invalid("Invalid Scene directory"))
}

fn locks<'a>(root: &Path, files: impl IntoIterator<Item = &'a str>) -> io::Result<Vec<File>> {
    let mut parents = BTreeSet::from([parent(root, JOURNAL)?]);
    for file in files {
        if !valid_scene(file) {
            return Err(invalid("Invalid Scene rename path"));
        }
        parents.insert(parent(root, file)?);
    }
    for folder in &parents {
        fs::create_dir_all(folder)?;
    }
    parents
        .into_iter()
        .map(|folder| write::lock_directory(&folder))
        .collect()
}

fn sync<'a>(root: &Path, files: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut folders = BTreeSet::from([parent(root, JOURNAL)?]);
        for file in files {
            folders.insert(parent(root, file)?);
        }
        for folder in folders {
            File::open(folder)?.sync_all()?;
        }
    }
    #[cfg(not(unix))]
    let _ = (root, files);
    Ok(())
}

fn snapshot(root: &Path, change: &Change<'_>, stamp: &str) -> io::Result<Value> {
    let old = write::existing(root, change.path)?;
    if old.as_deref().map(digest).as_deref() != change.expected {
        return Err(invalid(&format!(
            "Scene changed externally: {}",
            change.path
        )));
    }
    let backup = old
        .as_ref()
        .map(|bytes| {
            let target = resolve(root, change.path, true)?;
            write::backup(&parent(root, change.path)?, &target, stamp, bytes)
                .and_then(|file| relative(root, &file))
        })
        .transpose()?;
    Ok(
        json!({"path":change.path,"before":change.expected,"after":change.content.map(digest),"backup":backup}),
    )
}

fn journal_entries(raw: &[u8]) -> io::Result<Vec<Value>> {
    let journal: Value = serde_json::from_slice(raw).map_err(io::Error::other)?;
    let entries = journal["changes"]
        .as_array()
        .filter(|entries| entries.len() >= 2)
        .ok_or_else(|| invalid("Invalid Scene rename journal"))?;
    let mut seen = BTreeSet::new();
    if journal["version"] != 1 || journal.as_object().is_none_or(|fields| fields.len() != 2) {
        return Err(invalid("Invalid Scene rename journal version"));
    }
    for entry in entries {
        if entry.as_object().is_none_or(|fields| {
            fields.len() != 4
                || !["path", "before", "after", "backup"]
                    .iter()
                    .all(|key| fields.contains_key(*key))
        }) {
            return Err(invalid("Invalid Scene rename journal entry"));
        }
        let file = entry["path"]
            .as_str()
            .filter(|file| valid_scene(file) && seen.insert(*file))
            .ok_or_else(|| invalid("Invalid Scene rename journal path"))?;
        for key in ["before", "after"] {
            if !entry[key].is_null()
                && !entry[key]
                    .as_str()
                    .is_some_and(tools_core::resource::valid_digest)
            {
                return Err(invalid("Invalid Scene rename journal digest"));
            }
        }
        if entry["before"].is_null() {
            if !entry["backup"].is_null() || entry["after"].is_null() {
                return Err(invalid("Invalid Scene rename journal snapshot"));
            }
        } else if !entry["backup"].as_str().is_some_and(|backup| {
            backup.strip_prefix(file).is_some_and(|suffix| {
                suffix.starts_with('.') && suffix.ends_with(".bak") && !suffix.contains('/')
            })
        }) {
            return Err(invalid("Invalid Scene rename journal backup"));
        }
    }
    if entries
        .iter()
        .filter(|entry| entry["before"].is_null())
        .count()
        != 1
        || entries
            .iter()
            .filter(|entry| entry["after"].is_null())
            .count()
            != 1
    {
        return Err(invalid("Invalid Scene rename journal endpoints"));
    }
    Ok(entries.clone())
}

fn rollback(root: &Path, entries: &[Value], journal_hash: &str) -> io::Result<()> {
    // Verify every before/after revision before restoring any Scene.
    for entry in entries {
        let file = entry["path"].as_str().unwrap();
        let current = write::existing(root, file)?.as_deref().map(digest);
        if current.as_deref() != entry["before"].as_str()
            && current.as_deref() != entry["after"].as_str()
        {
            return Err(invalid(&format!("Scene rename recovery conflict: {file}")));
        }
        if let Some(backup) = entry["backup"].as_str() {
            let bytes = write::existing(root, backup)?
                .ok_or_else(|| invalid("Missing Scene rename backup"))?;
            if Some(digest(&bytes).as_str()) != entry["before"].as_str() {
                return Err(invalid("Scene rename backup changed"));
            }
        }
    }
    for entry in entries.iter().rev() {
        let file = entry["path"].as_str().unwrap();
        let current = write::existing(root, file)?.as_deref().map(digest);
        if current.as_deref() == entry["before"].as_str() {
            continue;
        }
        let content = entry["backup"]
            .as_str()
            .map(|backup| {
                write::existing(root, backup)?.ok_or_else(|| invalid("Missing Scene rename backup"))
            })
            .transpose()?;
        if content.as_deref().map(digest).as_deref() != entry["before"].as_str() {
            return Err(invalid("Scene rename backup changed during recovery"));
        }
        write::replace_checked(root, file, content.as_deref(), entry["after"].as_str())?;
    }
    sync(
        root,
        entries.iter().map(|entry| entry["path"].as_str().unwrap()),
    )?;
    write::replace_checked(root, JOURNAL, None, Some(journal_hash))?;
    sync(root, std::iter::empty())
}

/// The caller holds the workspace Scene catalogue lock.
pub fn recover(root: &Path) -> io::Result<()> {
    let Some(raw) = write::existing(root, JOURNAL)? else {
        return Ok(());
    };
    let entries = journal_entries(&raw)?;
    let _locks = locks(
        root,
        entries.iter().map(|entry| entry["path"].as_str().unwrap()),
    )?;
    if write::existing(root, JOURNAL)?.as_deref() != Some(&raw) {
        return Err(invalid("Scene rename journal changed externally"));
    }
    rollback(root, &entries, &digest(&raw))
}

/// Relocate a Scene and rewrite all referring Scenes as one recoverable operation.
/// The caller holds the workspace Scene catalogue lock.
pub fn rename(
    root: &Path,
    source: &str,
    destination: &str,
    content: &[u8],
    expected: &str,
    stamp: &str,
    rewrites: &[SceneRewrite],
) -> io::Result<Value> {
    let root = root.canonicalize()?;
    if write::existing(&root, JOURNAL)?.is_some() {
        return Err(invalid("Previous Scene rename requires recovery"));
    }
    let mut changes = vec![Change {
        path: destination,
        expected: None,
        content: Some(content),
    }];
    changes.extend(rewrites.iter().map(|rewrite| Change {
        path: &rewrite.path,
        expected: Some(&rewrite.expected),
        content: Some(&rewrite.content),
    }));
    changes.push(Change {
        path: source,
        expected: Some(expected),
        content: None,
    });
    let mut seen = BTreeSet::new();
    if changes.iter().any(|change| {
        !valid_scene(change.path)
            || !seen.insert(change.path)
            || change.content.is_some_and(|bytes| bytes.len() > MAX_WRITE)
    }) {
        return Err(invalid("Invalid Scene rename plan"));
    }
    let _locks = locks(&root, changes.iter().map(|change| change.path))?;
    for change in &changes {
        if write::existing(&root, change.path)?
            .as_deref()
            .map(digest)
            .as_deref()
            != change.expected
        {
            return Err(invalid(&format!(
                "Scene changed externally: {}",
                change.path
            )));
        }
    }
    let entries = changes
        .iter()
        .map(|change| snapshot(&root, change, stamp))
        .collect::<io::Result<Vec<_>>>()?;
    let journal =
        serde_json::to_vec(&json!({"version":1,"changes":entries})).map_err(io::Error::other)?;
    let journal_hash = digest(&journal);
    write::replace_checked(&root, JOURNAL, Some(&journal), None)?;
    sync(&root, changes.iter().map(|change| change.path))?;
    let result = (|| {
        for change in &changes {
            write::replace_checked(&root, change.path, change.content, change.expected)?;
        }
        sync(&root, changes.iter().map(|change| change.path))?;
        write::replace_checked(&root, JOURNAL, None, Some(&journal_hash))?;
        Ok(())
    })();
    if let Err(error) = result {
        return match rollback(&root, &entries, &journal_hash) {
            Ok(()) => Err(error),
            Err(recovery) => Err(io::Error::other(format!(
                "Scene rename failed: {error}; recovery required: {recovery}"
            ))),
        };
    }
    sync(&root, std::iter::empty())?;
    Ok(
        json!({"path":destination,"sha256":digest(content),"backup":entries.last().unwrap()["backup"],"renamed_from":source}),
    )
}
