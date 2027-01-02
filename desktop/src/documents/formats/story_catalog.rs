use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tools_core::quest_routes::{STORY_PAGES, StoryChapter, StoryPage, parse_story_page};
use tools_platform::{path, read};

pub const DIRECTORY: &str = "assets/memorial/page/episode";

pub struct StoryPart {
    pub page: StoryPage,
    pub chapters: Vec<StoryChapter>,
}

pub fn catalogue(root: &Path) -> Result<Vec<StoryPart>, String> {
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();
    for page in STORY_PAGES {
        let file = format!("{DIRECTORY}/{}", page.file);
        let raw =
            read::read_at(root, &file, 1024 * 1024).map_err(|error| format!("{file}: {error}"))?;
        let html = std::str::from_utf8(&raw).map_err(|error| format!("{file}: {error}"))?;
        let chapters = parse_story_page(page, html).map_err(|error| format!("{file}: {error}"))?;
        for episode in chapters.iter().flat_map(|chapter| &chapter.episodes) {
            if !seen.insert(episode.sid) {
                return Err(format!(
                    "SID {}: ストーリー一覧で重複しています。",
                    episode.sid
                ));
            }
        }
        parts.push(StoryPart { page, chapters });
    }
    let available = playback_ids(root, &seen)?;
    for episode in parts
        .iter_mut()
        .flat_map(|part| &mut part.chapters)
        .flat_map(|chapter| &mut chapter.episodes)
    {
        episode.sections = available
            .get(&episode.sid)
            .ok_or_else(|| format!("話SID {}: 再生HTMLがありません。", episode.sid))?
            .iter()
            .copied()
            .collect();
    }
    Ok(parts)
}

pub fn story_ids(root: &Path) -> Result<BTreeSet<u32>, String> {
    Ok(catalogue(root)?
        .into_iter()
        .flat_map(|part| part.chapters)
        .flat_map(|chapter| chapter.episodes)
        .flat_map(|episode| episode.sections)
        .collect())
}

/// Verifies playback existence from filenames without reading playback HTML.
fn playback_ids(
    root: &Path,
    required: &BTreeSet<u32>,
) -> Result<BTreeMap<u32, BTreeSet<u32>>, String> {
    let directory = path::resolve(root, DIRECTORY, false).map_err(|error| error.to_string())?;
    if !directory.is_dir() {
        return Err(format!("{DIRECTORY}: ストーリー一覧がありません。"));
    }
    let mut ids: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for entry in std::fs::read_dir(directory).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some((sid, part)) = name
            .strip_prefix("AdvPlayPage")
            .and_then(|name| name.strip_suffix(".html"))
            .and_then(|name| name.split_once('-'))
        else {
            continue;
        };
        if sid.is_empty()
            || !sid.bytes().all(|byte| byte.is_ascii_digit())
            || part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
        {
            continue;
        }
        let Ok(id) = sid.parse::<u32>() else {
            continue;
        };
        if !required.contains(&id) || sid != id.to_string() {
            continue;
        }
        let section: u32 = part
            .parse()
            .ok()
            .filter(|n| *n <= 99)
            .ok_or_else(|| format!("話SID {id}: 節番号が0～99の範囲外です。"))?;
        // The internal SID adds two decimal digits to the episode SID.
        let internal = id
            .checked_mul(100)
            .and_then(|base| base.checked_add(section))
            .ok_or_else(|| format!("話SID {id}: SIDがu32の範囲外です。"))?;
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(|error| error.to_string())?;
        if path::is_link(&metadata) {
            return Err("ストーリー一覧にリンクが含まれています。".into());
        }
        if metadata.is_file() && !ids.entry(id).or_default().insert(internal) {
            return Err(format!(
                "SID {internal}: 同じ節の再生HTMLが重複しています。"
            ));
        }
    }
    Ok(ids)
}
