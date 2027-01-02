use super::MAX_ROWS;
use crate::Result;
use serde_json::{json, Value};

const STORY_RANGES: &[(&str, u64, i64, i64, i64)] = &[
    ("オルタンシア伝", 1, 111, 122, 0),
    ("オルタンシア伝", 2, 123, 134, 0),
    ("オルタンシア伝", 3, 135, 150, 0),
    ("オルタンシア伝", 3, 195, 197, 0),
    ("外伝", 1, 251, 262, 0),
    ("外伝", 2, 263, 273, 0),
    ("外伝", 3, 274, 289, 0),
    ("ゼロ", 1, 0, 15, 110000),
    ("リローデッド", 1, 16, 26, 110000),
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoryCoordinate {
    pub kind: &'static str,
    pub part: u64,
    pub incremental: String,
    pub episode: u32,
    pub section: u32,
}

pub fn story_coordinate(id: u32) -> Option<StoryCoordinate> {
    let mut coordinate = episode_coordinate(id / 100)?;
    coordinate.section = id % 100;
    Some(coordinate)
}

pub(super) fn episode_coordinate(id: u32) -> Option<StoryCoordinate> {
    for (kind, part, low, high, offset) in STORY_RANGES {
        let n = id as i64 - offset;
        let inc = n.div_euclid(100);
        let ep = n.rem_euclid(100);
        if (*low..=*high).contains(&inc) {
            return Some(StoryCoordinate {
                kind,
                part: *part,
                incremental: if *offset == 0 {
                    inc.to_string()
                } else {
                    format!("{inc:02}")
                },
                episode: ep as u32,
                section: 0,
            });
        }
    }
    None
}
pub fn classify(id: u32) -> Option<Value> {
    let story = story_coordinate(id)?;
    Some(
        json!({"kind":story.kind,"part":story.part,"incremental":story.incremental,"episode":story.episode,"section":story.section}),
    )
}
pub fn classify_batch(ids: &[u32]) -> Result<Value> {
    if ids.len() > MAX_ROWS {
        return Err("Quest件数が上限を超えています。".into());
    }
    Ok(json!(ids
        .iter()
        .map(|id| json!({"id":id,"story":classify(*id)}))
        .collect::<Vec<_>>()))
}

/// クー館の種別11は共通区分00の8件だけが割当済み。
pub fn hall_label(id: u32) -> Result<Option<&'static str>> {
    const LABELS: [&str; 8] = [
        "ゴールド初級",
        "ゴールド中級",
        "ゴールド上級",
        "ゴールド超級",
        "強化素材初級",
        "強化素材中級",
        "強化素材上級",
        "強化素材超級",
    ];
    match id {
        // 配列位置 = QuestID − ゴールド初級のID。
        1_100_001..=1_100_008 => Ok(Some(LABELS[(id - 1_100_001) as usize])),
        1_100_000..=1_199_999 if story_coordinate(id).is_none() => Err(format!(
            "クー館の未割当QuestIDです（{id}）。1100001～1100008を指定してください。"
        )),
        _ => Ok(None),
    }
}
