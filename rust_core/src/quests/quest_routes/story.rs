use super::coordinates::episode_coordinate;
use crate::Result;

#[derive(Clone, Copy)]
pub struct StoryPage {
    pub file: &'static str,
    pub kind: &'static str,
    pub part: u64,
}

pub const STORY_PAGES: [StoryPage; 8] = [
    StoryPage {
        file: "EpisodeMainPage1.html",
        kind: "オルタンシア伝",
        part: 1,
    },
    StoryPage {
        file: "EpisodeMainPage2.html",
        kind: "オルタンシア伝",
        part: 2,
    },
    StoryPage {
        file: "EpisodeMainPage3.html",
        kind: "オルタンシア伝",
        part: 3,
    },
    StoryPage {
        file: "EpisodeSubPage1.html",
        kind: "外伝",
        part: 1,
    },
    StoryPage {
        file: "EpisodeSubPage2.html",
        kind: "外伝",
        part: 2,
    },
    StoryPage {
        file: "EpisodeSubPage3.html",
        kind: "外伝",
        part: 3,
    },
    StoryPage {
        file: "EpisodeZeroPage.html",
        kind: "ゼロ",
        part: 1,
    },
    StoryPage {
        file: "EpisodeReloadedPage.html",
        kind: "リローデッド",
        part: 1,
    },
];

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct StoryEpisode {
    pub sid: u32,
    pub number: u32,
    pub title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct StoryChapter {
    pub title: String,
    pub episodes: Vec<StoryEpisode>,
}

const CHAPTER: &str = r#"<div class="intervalMainArea">"#;
const CHAPTER_END: &str = "<!--intervalMainArea-->";
const ROW: &str = r#"<div class="intervalSubArea">"#;
const CHAPTER_TITLE: &str = r#"<div class="toggleTitle">"#;
const EPISODE_TITLE: &str = r#"<div class="storyTitle">"#;
const SID_HREF: &str = "AdvRedirectPage.html?sid=";

/// Reads only the authorized list structure, preserving the authored chapter
/// and episode order. No HTML is executed or exported.
pub fn parse_story_page(page: StoryPage, html: &str) -> Result<Vec<StoryChapter>> {
    let mut chapters = Vec::new();
    for block in html.split(CHAPTER).skip(1) {
        let (block, _) = block
            .split_once(CHAPTER_END)
            .ok_or("章の終了マーカーがありません。")?;
        let title = title_text(block, CHAPTER_TITLE, true)?;
        let mut episodes = Vec::new();
        for row in block.split(ROW).skip(1) {
            let sid = episode_sid(row)?;
            // Developer-confirmed exclusions from the Zero list.
            if page.file == "EpisodeZeroPage.html" && matches!(sid, 11..=16 | 111501) {
                continue;
            }
            let coordinate =
                episode_coordinate(sid).ok_or_else(|| format!("SID {sid}: 採用対象外です。"))?;
            if coordinate.kind != page.kind || coordinate.part != page.part {
                return Err(format!("SID {sid}: 一覧の部と採番規則が一致しません。"));
            }
            episodes.push(StoryEpisode {
                sid,
                number: coordinate.episode,
                title: title_text(row, EPISODE_TITLE, false)?,
                sections: Vec::new(),
            });
        }
        chapters.push(StoryChapter { title, episodes });
    }
    if chapters.is_empty() {
        return Err("章一覧がありません。".into());
    }
    Ok(chapters)
}

fn title_text(block: &str, marker: &str, paragraph: bool) -> Result<String> {
    let (_, value) = block.split_once(marker).ok_or("タイトルがありません。")?;
    let (value, _) = value
        .split_once("</div>")
        .ok_or("タイトルの終了タグがありません。")?;
    let value = value.trim();
    let value = if paragraph {
        value
            .strip_prefix("<p>")
            .and_then(|value| value.strip_suffix("</p>"))
            .ok_or("章タイトルの構造が不正です。")?
            .trim()
    } else {
        value
    };
    if value.is_empty() || value.contains(['<', '>']) {
        return Err("タイトルの構造が不正です。".into());
    }
    Ok(value.to_owned())
}

fn episode_sid(row: &str) -> Result<u32> {
    let href = story_href(row).ok_or("話のSIDリンクがありません。")?;
    let sid = href
        .strip_suffix("&storyIndex=0")
        .or_else(|| href.strip_suffix("&amp;storyIndex=0"))
        .ok_or("話の起動パラメータが不正です。")?;
    Ok(crate::canonical(sid, 0, u32::MAX as u64)? as u32)
}

fn story_href(mut row: &str) -> Option<&str> {
    while let Some((_, tag)) = row.split_once('<') {
        if let Some(comment) = tag.strip_prefix("!--") {
            row = comment.split_once("-->")?.1;
            continue;
        }
        let mut quote = None;
        let end = tag.char_indices().find_map(|(index, ch)| {
            if let Some(current) = quote {
                if ch == current {
                    quote = None;
                }
            } else if matches!(ch, '"' | '\'') {
                quote = Some(ch);
            } else if ch == '>' {
                return Some(index);
            }
            None
        })?;
        row = &tag[end + 1..];
        let href = tag[..end]
            .strip_prefix('a')
            .filter(|attributes| attributes.starts_with(|ch: char| ch.is_ascii_whitespace()))
            .and_then(anchor_href)
            .and_then(|href| href.strip_prefix(SID_HREF));
        if let Some(href) = href {
            return Some(href);
        }
    }
    None
}

fn anchor_href(mut attributes: &str) -> Option<&str> {
    loop {
        attributes = attributes.trim_start();
        let end = attributes
            .find(['=', ' ', '\t', '\r', '\n'])
            .unwrap_or(attributes.len());
        if end == 0 {
            return None;
        }
        let (name, rest) = attributes.split_at(end);
        attributes = rest.trim_start();
        let Some(value) = attributes.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (text, rest) = match value.as_bytes().first()? {
            b'"' | b'\'' => value[1..].split_once(char::from(value.as_bytes()[0]))?,
            _ => value.split_at(
                value
                    .find(|ch: char| ch.is_ascii_whitespace())
                    .unwrap_or(value.len()),
            ),
        };
        if name.eq_ignore_ascii_case("href") {
            return Some(text);
        }
        attributes = rest;
    }
}
