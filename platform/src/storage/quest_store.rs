use crate::{
    path::{invalid, is_link, relative, resolve},
    read::{digest, read_at},
    write,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
use tools_core::{
    drafts,
    quest_index::{self, FileEntry},
    quest_routes,
};

const QUEST_FOLDER: &str = "out/quest";
const TITLE_FILE: &str = "out/.development_tool_suite/quest_titles.json";
const BACKUP_FOLDER: &str = "out/.development_tool_suite/quest_reorder_backups";
const DRAFT_FOLDER: &str = "out/.development_tool_suite/drafts";
const ROUTE_FILE: &str = "out/data/quest/quest_routes.json";
const MAX_QUEST_BYTES: usize = 5 * 1024 * 1024;
const CONFLICT: &str = "Quest files changed externally; reload the Quest list";

struct Index {
    entries: Vec<FileEntry>,
    titles: Value,
    unmanaged: Vec<String>,
    locked: bool,
    title_hash: Option<String>,
}
impl Index {
    fn output(&self) -> io::Result<Value> {
        quest_index::index(
            &self.entries,
            self.titles.as_object().expect("titles object"),
            &self.unmanaged,
            self.locked,
        )
        .map_err(io::Error::other)
    }
}

fn locks(root: &Path, create: bool) -> io::Result<Vec<File>> {
    let mut locks = Vec::new();
    if let Some(lock) = write::quest_root_lock(root, create)? {
        locks.push(lock);
    }
    let mut folders = BTreeSet::new();
    for anchor in [
        format!("{QUEST_FOLDER}/.anchor"),
        TITLE_FILE.to_owned(),
        format!("{DRAFT_FOLDER}/.anchor"),
        ROUTE_FILE.to_owned(),
    ] {
        let path = resolve(root, &anchor, false)?;
        let folder = path
            .parent()
            .ok_or_else(|| invalid("Invalid Quest directory"))?
            .to_owned();
        if folder.is_dir() {
            folders.insert(folder);
        }
    }
    for folder in folders {
        locks.push(write::lock_directory(&folder)?);
    }
    Ok(locks)
}

fn create_parent(root: &Path, path: &str) -> io::Result<()> {
    let target = resolve(root, path, false)?;
    fs::create_dir_all(
        target
            .parent()
            .ok_or_else(|| invalid("Invalid Quest parent"))?,
    )?;
    resolve(root, path, false)?;
    Ok(())
}

fn scan(root: &Path) -> io::Result<Index> {
    let folder = resolve(root, &format!("{QUEST_FOLDER}/.anchor"), false)?;
    let mut entries = Vec::new();
    let mut unmanaged = Vec::new();
    if folder.parent().is_some_and(Path::is_dir) {
        for item in fs::read_dir(folder.parent().expect("Quest folder"))? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| invalid("Invalid Quest filename"))?;
            let metadata = fs::symlink_metadata(item.path())?;
            if is_link(&metadata) {
                return Err(invalid("Quest folder contains a symbolic link"));
            }
            if !metadata.is_file() || !name.to_ascii_lowercase().ends_with(".json") {
                continue;
            }
            let Some(id) = quest_index::parse_file_name(&name) else {
                unmanaged.push(name);
                continue;
            };
            let path = format!("{QUEST_FOLDER}/{name}");
            let content = read_at(root, &path, MAX_QUEST_BYTES)?;
            entries.push(FileEntry {
                id,
                path,
                size: content.len() as u64,
                sha256: digest(&content),
            });
            if entries.len() > quest_index::MAX_FILES {
                return Err(invalid("Quest file count exceeds limit"));
            }
        }
    }
    entries.sort_by_key(|file| file.id);
    unmanaged.sort();
    let raw = write::existing(root, TITLE_FILE)?;
    let title_hash = raw.as_deref().map(digest);
    let titles = quest_index::titles(raw.as_deref()).map_err(io::Error::other)?;
    let locked = match write::existing(root, ROUTE_FILE) {
        Ok(None) => false,
        Ok(Some(raw)) => quest_routes::parse(&raw).map_or(true, |value| {
            value.as_object().is_none_or(|rows| !rows.is_empty())
        }),
        Err(_) => true,
    };
    Ok(Index {
        entries,
        titles,
        unmanaged,
        locked,
        title_hash,
    })
}

pub fn index(root: &Path) -> io::Result<Value> {
    let _locks = locks(root, false)?;
    scan(root)?.output()
}

pub fn title(root: &Path, request: &Value) -> io::Result<Value> {
    let _locks = locks(root, true)?;
    let data = scan(root)?;
    let id = u32::try_from(crate::number(request, "id")?).map_err(io::Error::other)?;
    let plan = quest_index::title_plan(
        &data.entries,
        data.titles.as_object().expect("titles object"),
        &data.unmanaged,
        data.locked,
        id,
        crate::text(request, "title")?,
        crate::text(request, "revision")?,
    )
    .map_err(io::Error::other)?;
    create_parent(root, TITLE_FILE)?;
    let before = data.title_hash;
    write::replace_checked(
        root,
        TITLE_FILE,
        Some(crate::text(&plan, "content")?.as_bytes()),
        before.as_deref(),
    )?;
    sync_directories(root, [TITLE_FILE])?;
    scan(root)?.output()
}

#[derive(Clone)]
struct Snapshot {
    file: String,
    hash: String,
}
struct Change {
    path: String,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
}

fn save_snapshot(root: &Path, path: String, bytes: &[u8]) -> io::Result<Snapshot> {
    let target = resolve(root, &path, false)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(Snapshot {
        file: path,
        hash: digest(bytes),
    })
}

fn before(root: &Path, path: &str, backup: &str) -> io::Result<Option<Snapshot>> {
    let Some(bytes) = write::existing(root, path)? else {
        return Ok(None);
    };
    let basename = path
        .rsplit('/')
        .next()
        .ok_or_else(|| invalid("Invalid backup filename"))?;
    save_snapshot(root, format!("{backup}/{basename}"), &bytes).map(Some)
}

fn install(root: &Path, change: &Change, rollback: bool) -> io::Result<()> {
    let (expected, new) = if rollback {
        (&change.after, &change.before)
    } else {
        (&change.before, &change.after)
    };
    let expected = expected.as_ref().map(|s| s.hash.as_str());
    if rollback {
        let current = write::existing(root, &change.path)?.as_deref().map(digest);
        if current.as_deref() == new.as_ref().map(|s| s.hash.as_str()) {
            return Ok(());
        }
    }
    let content = new
        .as_ref()
        .map(|s| {
            let bytes = read_at(root, &s.file, write::MAX_WRITE)?;
            if digest(&bytes) != s.hash {
                return Err(invalid("Quest transaction backup changed"));
            }
            Ok(bytes)
        })
        .transpose()?;
    write::replace_checked(root, &change.path, content.as_deref(), expected)
}

fn sync_directories<'a>(root: &Path, paths: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    #[cfg(unix)]
    {
        let folders = paths
            .into_iter()
            .map(|path| {
                resolve(root, path, false)
                    .map(|target| target.parent().expect("destination parent").to_owned())
            })
            .collect::<io::Result<BTreeSet<_>>>()?;
        for folder in folders {
            File::open(folder)?.sync_all()?;
        }
    }
    #[cfg(not(unix))]
    let _ = (root, paths);
    Ok(())
}

fn rollback(root: &Path, changes: &[Change], backup: &str, error: io::Error) -> io::Error {
    let result = (|| {
        for previous in changes.iter().rev() {
            install(root, previous, true)?;
        }
        sync_directories(root, changes.iter().map(|change| change.path.as_str()))
    })();
    match result {
        Ok(()) => error,
        Err(rollback) => io::Error::other(format!(
            "Quest transaction failed: {error}; rollback failed: {rollback}; backup: {backup}"
        )),
    }
}

fn execute(
    root: &Path,
    changes: &[Change],
    backup: &str,
    mut apply: impl FnMut(&Path, &Change) -> io::Result<()>,
) -> io::Result<()> {
    for (index, change) in changes.iter().enumerate() {
        if let Err(error) = apply(root, change) {
            return Err(rollback(root, &changes[..index], backup, error));
        }
    }
    if let Err(error) = sync_directories(root, changes.iter().map(|change| change.path.as_str())) {
        return Err(rollback(root, changes, backup, error));
    }
    Ok(())
}

fn prepare_changes(
    root: &Path,
    data: &Index,
    plan: &Value,
    backup: &str,
) -> io::Result<Vec<Change>> {
    let mappings = plan["mappings"]
        .as_object()
        .ok_or_else(|| invalid("Invalid Quest reorder plan"))?;
    let mut original = BTreeMap::new();
    let mut targets = BTreeMap::new();
    for entry in &data.entries {
        let snap = before(root, &entry.path, backup)?.ok_or_else(|| invalid(CONFLICT))?;
        if snap.hash != entry.sha256 {
            return Err(invalid(CONFLICT));
        }
        original.insert(entry.path.clone(), Some(snap.clone()));
        targets.insert(
            crate::text(&plan["mappings"], &entry.path)?.to_owned(),
            Some(snap),
        );
    }
    for (old, new) in mappings {
        let new = new
            .as_str()
            .ok_or_else(|| invalid("Invalid Quest target"))?;
        let draft = crate::text(&plan["draft_paths"], old)?;
        if let Some(snap) = before(root, draft, backup)? {
            let bytes = read_at(root, &snap.file, drafts::MAX_BYTES)?;
            let remap = drafts::remap_quest(&bytes, old, new).map_err(io::Error::other)?;
            let target = crate::text(&remap, "to")?.to_owned();
            let stage = format!(
                "{backup}/.new-{}",
                target.rsplit('/').next().expect("draft filename")
            );
            let after = save_snapshot(root, stage, crate::text(&remap, "content")?.as_bytes())?;
            original.insert(draft.to_owned(), Some(snap));
            targets.insert(target, Some(after));
        }
    }
    original.insert(TITLE_FILE.to_owned(), before(root, TITLE_FILE, backup)?);
    targets.insert(
        TITLE_FILE.to_owned(),
        Some(save_snapshot(
            root,
            format!("{backup}/.new-quest_titles.json"),
            crate::text(plan, "content")?.as_bytes(),
        )?),
    );
    for path in targets.keys() {
        if !original.contains_key(path) {
            // A stale destination draft is backed up too; a new Quest destination must be vacant.
            let snapshot = before(root, path, backup)?;
            if path.starts_with(&format!("{QUEST_FOLDER}/")) && snapshot.is_some() {
                return Err(invalid(CONFLICT));
            }
            original.insert(path.clone(), snapshot);
        }
    }
    Ok(original
        .into_iter()
        .map(|(path, before)| Change {
            after: targets.remove(&path).flatten(),
            path,
            before,
        })
        .collect())
}

pub fn reorder(root: &Path, request: &Value) -> io::Result<Value> {
    let _locks = locks(root, true)?;
    let data = scan(root)?;
    let result = data.output()?;
    if result["revision"] != crate::text(request, "revision")? {
        return Err(invalid(CONFLICT));
    }
    let order: Vec<String> =
        serde_json::from_value(request["ordered_paths"].clone()).map_err(io::Error::other)?;
    if data.entries.is_empty() && order.is_empty() {
        return Ok(result);
    }
    let titles: BTreeMap<String, String> =
        serde_json::from_value(data.titles.clone()).map_err(io::Error::other)?;
    let plan = quest_index::reorder_output(
        quest_index::reorder(&data.entries, &titles, &order, data.locked)
            .map_err(io::Error::other)?,
    )
    .map_err(io::Error::other)?;
    if plan["changed"] == false {
        return Ok(result);
    }
    let identifier = crate::text(request, "backup_id")?;
    if identifier.is_empty()
        || identifier.len() > 64
        || !identifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(invalid("Invalid backup identifier"));
    }
    let backup = format!("{BACKUP_FOLDER}/{identifier}");
    let folder = resolve(root, &backup, false)?;
    fs::create_dir_all(folder.parent().expect("backup parent"))?;
    fs::create_dir(&folder)?;
    create_parent(root, TITLE_FILE)?;
    let changes = prepare_changes(root, &data, &plan, &backup)?;
    #[cfg(unix)]
    File::open(&folder)?.sync_all()?;
    let latest = scan(root)?;
    if latest.output()?["revision"] != result["revision"] || latest.locked {
        return Err(invalid(CONFLICT));
    }
    execute(root, &changes, &backup, |root, change| {
        install(root, change, false)
    })?;
    // Only temporary files generated for remapped content are removed after commit.
    for change in &changes {
        if let Some(after) = &change.after
            && after.file.starts_with(&format!("{backup}/.new-"))
        {
            fs::remove_file(resolve(root, &after.file, true)?)?;
        }
    }
    let mut result = scan(root)?.output()?;
    result["moved"] = json!(
        order
            .iter()
            .map(|old| json!({"from":old,"to":plan["mappings"][old]}))
            .collect::<Vec<_>>()
    );
    result["backup_folder"] = json!(backup);
    Ok(result)
}

pub fn create(root: &Path, request: &Value, mut input: impl Read) -> io::Result<Value> {
    let root = root.canonicalize()?;
    let _locks = locks(&root, true)?;
    let revision = crate::text(request, "revision")?;
    if scan(&root)?.output()?["revision"] != revision {
        return Err(invalid(CONFLICT));
    }
    let records: Vec<(u32, usize)> =
        serde_json::from_value(request["files"].clone()).map_err(io::Error::other)?;
    if records.is_empty() || records.len() > 100 {
        return Err(invalid("Invalid Quest generation batch size"));
    }
    create_parent(&root, &format!("{QUEST_FOLDER}/.anchor"))?;
    let folder = resolve(&root, &format!("{QUEST_FOLDER}/.anchor"), false)?;
    let mut seen = BTreeSet::new();
    let mut staged = Vec::new();
    let mut changes = Vec::new();
    for (id, length) in records {
        if !seen.insert(id) || length == 0 || length > MAX_QUEST_BYTES {
            return Err(invalid("Invalid generated Quest file"));
        }
        let path = format!("{QUEST_FOLDER}/{id}.json");
        if write::existing(&root, &path)?.is_some() {
            return Err(invalid(CONFLICT));
        }
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes)?;
        let document = tools_core::quest::parse(&bytes).map_err(io::Error::other)?;
        if let Some(finding) = tools_core::quest::validate(&document).first() {
            return Err(io::Error::other(finding.message.clone()));
        }
        let temp = write::create_temp(folder.parent().expect("Quest folder"), &bytes)?;
        let snapshot = Snapshot {
            file: relative(&root, &temp.0)?,
            hash: digest(&bytes),
        };
        staged.push(temp);
        changes.push(Change {
            path,
            before: None,
            after: Some(snapshot),
        });
    }
    if input.read(&mut [0])? != 0 {
        return Err(invalid("Unexpected generated Quest data"));
    }
    if scan(&root)?.output()?["revision"] != revision {
        return Err(invalid(CONFLICT));
    }
    execute(&root, &changes, "generated Quest batch", |root, change| {
        install(root, change, false)
    })?;
    Ok(
        json!({"created":changes.iter().map(|change|&change.path).collect::<Vec<_>>(),"count":changes.len(),"index":scan(&root)?.output()?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tools-quest-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            fs::create_dir_all(path.join(QUEST_FOLDER)).unwrap();
            fs::write(path.join("out/quest/10.json"), b"{\"first\":1}\n").unwrap();
            fs::write(path.join("out/quest/42.json"), b"{\"second\":2}\n").unwrap();
            Self(path)
        }
        fn read(&self, path: &str) -> Vec<u8> {
            fs::read(self.0.join(path)).unwrap()
        }
        fn request(&self, backup: &str) -> Value {
            json!({"ordered_paths":["out/quest/42.json","out/quest/10.json"],"revision":index(&self.0).unwrap()["revision"],"backup_id":backup})
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn reorder_durable_backups_titles_and_drafts() {
        let root = Fixture::new();
        let revision = index(&root.0).unwrap()["revision"].clone();
        title(
            &root.0,
            &json!({"id":42,"title":"Second","revision":revision}),
        )
        .unwrap();
        let draft = drafts::create(
            "quest",
            "out/quest/42.json",
            &json!({"edited":true}),
            None,
            "test",
        )
        .unwrap();
        let old = format!("out/{}", draft["name"].as_str().unwrap());
        fs::create_dir_all(root.0.join(DRAFT_FOLDER)).unwrap();
        fs::write(root.0.join(&old), draft["content"].as_str().unwrap()).unwrap();
        let result = reorder(&root.0, &root.request("success")).unwrap();
        assert_eq!(result["items"][0]["title"], "Second");
        assert_eq!(root.read("out/quest/1.json"), b"{\"second\":2}\n");
        assert!(!root.0.join("out/quest/42.json").exists());
        assert!(!root.0.join(&old).exists());
        let new = format!("out/{}", drafts::name("quest", "out/quest/1.json").unwrap());
        assert_eq!(
            drafts::load(&root.read(&new), "quest", "out/quest/1.json").unwrap()["data"]["edited"],
            true
        );
        let backup = result["backup_folder"].as_str().unwrap();
        assert_eq!(root.read(&format!("{backup}/42.json")), b"{\"second\":2}\n");
        assert!(root.0.join(format!("{backup}/quest_titles.json")).is_file());
    }

    #[test]
    fn partial_failure_rolls_back_and_preserves_unrelated_file() {
        let root = Fixture::new();
        let _locks = locks(&root.0, true).unwrap();
        let data = scan(&root.0).unwrap();
        let mappings = quest_index::reorder(
            &data.entries,
            &BTreeMap::new(),
            &["out/quest/42.json".into(), "out/quest/10.json".into()],
            false,
        )
        .unwrap();
        let plan = quest_index::reorder_output(mappings).unwrap();
        let backup = format!("{BACKUP_FOLDER}/failure");
        fs::create_dir_all(root.0.join(&backup)).unwrap();
        let changes = prepare_changes(&root.0, &data, &plan, &backup).unwrap();
        let mut calls = 0;
        let failure = execute(&root.0, &changes, &backup, |root, change| {
            calls += 1;
            if calls == 2 {
                return Err(invalid("synthetic write failure"));
            }
            install(root, change, false)
        });
        assert!(failure.is_err());
        assert_eq!(root.read("out/quest/10.json"), b"{\"first\":1}\n");
        assert_eq!(root.read("out/quest/42.json"), b"{\"second\":2}\n");
        assert!(!root.0.join("out/quest/1.json").exists());
        assert!(!root.0.join(TITLE_FILE).exists());
    }

    #[test]
    fn rollback_does_not_remove_externally_created_destination() {
        let root = Fixture::new();
        let _locks = locks(&root.0, true).unwrap();
        let backup = format!("{BACKUP_FOLDER}/external");
        fs::create_dir_all(root.0.join(&backup)).unwrap();
        let snapshot =
            save_snapshot(&root.0, format!("{backup}/source.json"), b"same bytes").unwrap();
        let changes = [
            Change {
                path: "out/quest/1.json".into(),
                before: None,
                after: Some(snapshot.clone()),
            },
            Change {
                path: "out/quest/2.json".into(),
                before: None,
                after: Some(snapshot),
            },
        ];
        let result = execute(&root.0, &changes, &backup, |root, change| {
            if change.path.ends_with("/2.json") {
                fs::write(root.join(&change.path), b"same bytes")?;
            }
            install(root, change, false)
        });
        assert!(result.is_err());
        assert!(!root.0.join("out/quest/1.json").exists());
        assert_eq!(root.read("out/quest/2.json"), b"same bytes");
    }

    #[test]
    fn stale_revision_and_registered_routes_block_reorder() {
        let root = Fixture::new();
        let stale = root.request("stale");
        fs::write(root.0.join("out/quest/10.json"), b"changed").unwrap();
        assert!(reorder(&root.0, &stale).is_err());
        fs::create_dir_all(root.0.join("out/data/quest")).unwrap();
        fs::write(root.0.join(ROUTE_FILE), b"{\"route\":42}").unwrap();
        assert!(index(&root.0).unwrap()["reorder_locked"] == true);
        assert!(reorder(&root.0, &root.request("locked")).is_err());
    }

    #[test]
    fn create_batch_checks_all_files_before_publishing() {
        let root = Fixture::new();
        let revision = index(&root.0).unwrap()["revision"].clone();
        let mut fixture =
            tools_core::quest::parse(include_bytes!("../../../tests/fixtures/quest/101.json"))
                .unwrap();
        fixture["ap_cost"] = json!(tools_core::quest::DEFAULT_AP_COST);
        let raw = tools_core::quest::serialize(&fixture).unwrap();
        let first = raw.as_bytes();
        let second = raw.as_bytes();
        let duplicate = json!({"revision":revision,"files":[[1,first.len()],[10,second.len()]]});
        assert!(create(&root.0, &duplicate, [first, second].concat().as_slice()).is_err());
        assert!(!root.0.join("out/quest/1.json").exists());
        let valid = json!({"revision":revision,"files":[[1,first.len()],[2,second.len()]]});
        let result = create(&root.0, &valid, [first, second].concat().as_slice()).unwrap();
        assert_eq!(result["count"], 2);
        assert_eq!(root.read("out/quest/2.json"), second);
    }
}
