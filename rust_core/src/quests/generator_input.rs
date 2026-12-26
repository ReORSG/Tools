//! Parsing for transient form input shared by the generator and its presets.
use crate::{canonical, quest, Result, MAX_SAFE_COUNT};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[derive(serde::Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub(crate) enum Generation<'a> {
    Preview {
        output: &'a str,
        count: i64,
    },
    Submit {
        output: &'a str,
        count: i64,
        confirmed: bool,
        dirty: bool,
        current: Option<&'a str>,
        #[serde(borrow)]
        paths: Vec<&'a str>,
    },
    Created {
        count: usize,
        dirty: bool,
    },
}

impl Generation<'_> {
    pub(crate) fn action(self) -> Result<&'static str> {
        match self {
            Self::Submit { confirmed: false, .. } =>
                Err("現在の条件で「生成結果を確認」を実行してください。".into()),
            Self::Preview { output: "editor", count }
            | Self::Submit { output: "editor", count, .. } if count != 1 =>
                Err("編集画面への反映は1件のみです。".into()),
            Self::Preview { .. } => Ok("preview"),
            Self::Submit { output: "editor", dirty, .. } =>
                Ok(if dirty { "confirm_replace" } else { "replace" }),
            Self::Submit { dirty: true, current: Some(path), paths, .. } if paths.contains(&path) =>
                Err("編集中の未保存クエストと保存先IDが重複します。先に保存するか編集を破棄してください。".into()),
            Self::Submit { .. } => Ok("create"),
            Self::Created { count: 1, dirty: false } => Ok("open"),
            Self::Created { .. } => Ok("keep"),
        }
    }
}

fn trim_id(token: &str) -> &str {
    token.trim_matches(crate::editor::browser_text::is_whitespace)
}

pub(crate) fn enemy_ids(raw: &str, toggle: Option<u32>) -> Result<Vec<u32>> {
    let mut ids = Vec::new();
    let text = trim_id(raw);
    if !text.is_empty() {
        // Report syntax errors before overflow, and overflow before duplicates.
        let parts = text.split(',').map(trim_id);
        if parts
            .clone()
            .any(|s| s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("敵IDはカンマ区切りの整数で指定してください。".into());
        }
        let mut seen = BTreeSet::new();
        for part in parts {
            let id = part
                .parse::<u32>()
                .map_err(|_| "敵IDが整数の範囲外です。")?;
            ids.push(id);
            seen.insert(id);
        }
        if seen.len() != ids.len() {
            return Err("敵IDが重複しています。".into());
        }
    }
    if let Some(id) = toggle {
        if let Some(at) = ids.iter().position(|n| *n == id) {
            ids.remove(at);
        } else {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn integer(v: &Value) -> Option<i64> {
    v.as_i64().filter(|n| n.unsigned_abs() <= MAX_SAFE_COUNT)
}
fn number(v: &Value, label: &str) -> Result<i64> {
    integer(v).ok_or_else(|| format!("{label}は整数で指定してください。"))
}
fn count(v: &Value) -> Result<u64> {
    canonical(
        v.as_str().ok_or("Missing reward count")?.trim(),
        1,
        MAX_SAFE_COUNT,
    )
}

pub(crate) fn rewards(rows: &Value) -> Result<Vec<Value>> {
    rows.as_array()
        .ok_or("Missing clear rewards")?
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let id = canonical(row[0].as_str().unwrap_or_default(), 1, u32::MAX.into())
                .map_err(|_| format!("初回報酬{}: Item IDは1～4294967295の整数です。", i + 1))?;
            Ok(json!({"item_id":id,"count":count(&row[1])?}))
        })
        .collect()
}

fn percentage(input: &Value, label: &str) -> Result<f64> {
    let raw = input.as_str().unwrap_or_default();
    let error = || format!("{label}は0～100%、0.01%単位で入力してください。");
    let (whole, fraction) = raw
        .split_once('.')
        .map_or((raw, None), |(a, b)| (a, Some(b)));
    if canonical(whole, 0, 100).is_err()
        || fraction
            .is_some_and(|s| !(1..=2).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(error());
    }
    raw.parse::<f64>()
        .ok()
        .filter(|n| *n <= 100.)
        .ok_or_else(error)
}
fn drop_rules(rows: &Value) -> Result<Vec<Value>> {
    rows.as_array()
        .ok_or("Missing drop rules")?
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let id = integer(&row["item"])
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("Drop候補{}のItem IDは整数で指定してください。", i + 1))?;
            let rate = [
                percentage(&row["rate"][0], "重み最小")?,
                percentage(&row["rate"][1], "重み最大")?,
            ];
            let counts = [count(&row["count"][0])?, count(&row["count"][1])?];
            Ok(json!({"item_id":id,"probability_percent":rate,"count":counts}))
        })
        .collect()
}

fn ranges(rows: &Value) -> Result<Map<String, Value>> {
    let mut ranges = Map::new();
    for row in rows.as_array().ok_or("Missing ranges")? {
        let key = row["key"].as_str().ok_or("Missing range key")?;
        let label = row["label"].as_str().ok_or("Missing range label")?;
        let values = row["values"].as_array().ok_or("Missing range values")?;
        if values.iter().any(|n| integer(n).is_none()) {
            return Err(format!("{label}の範囲は整数を入力してください。"));
        }
        ranges.insert(key.into(), Value::Array(values.clone()));
    }
    Ok(ranges)
}

pub(crate) fn config(v: &Value) -> Result<Value> {
    let ranges = ranges(&v["ranges"])?;
    let ids = enemy_ids(v["enemies"].as_str().ok_or("Missing enemy IDs")?, None)?;
    let rules = drop_rules(&v["rules"])?;
    let rewards = rewards(&v["rewards"])?;
    let preset = v["preset"] == true;
    let status = |key: &str| {
        quest::editor_status_value(key, v[key].as_str().unwrap_or_default())
            .map_err(|e| format!("{key}: {e}"))
    };
    let object = if preset && v["objecttype"] == "" {
        Value::Null
    } else {
        status("objecttype")?
    };
    let animation = status("animationeffect")?;
    let boss = status("bosstype")?;
    let drops = [
        number(&v["drop_min"], "候補明細数最小")?,
        number(&v["drop_max"], "候補明細数最大")?,
    ];
    let mut result = json!({"clear_rewards":rewards,"objecttype":object,"animationeffect":animation,"bosstype":boss,
        "drop_rules":rules,"drop_count":drops});
    if let Some(path) = v["master"].as_str().filter(|p| !p.is_empty()) {
        result["item_master_path"] = json!(path);
    }
    result["wave_count"] = json!(number(&v["waves"], "ウェーブ数")?);
    result["quest_count"] = json!(if preset {
        1
    } else {
        number(&v["quests"], "クエスト作成数")?
    });
    result["mode"] = v["mode"].clone();
    result["min_count"] = json!(number(&v["min_count"], "敵数・最小")?);
    result["max_count"] = json!(number(&v["max_count"], "敵数・最大")?);
    result["seed"] = json!(if preset {
        0
    } else {
        number(&v["seed"], "乱数シード")?
    });
    result["enemy_ids"] = json!(ids);
    result["ranges"] = Value::Object(ranges);
    result["slots"] = v["slots"].clone();
    result["attributes"] = v["attributes"].clone();
    Ok(result)
}
