use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: &'static str,
    pub code: &'static str,
    pub path: String,
    pub message: String,
    pub wave: String,
    pub slot: String,
    pub item: String,
    pub source: &'static str,
}

pub(super) fn finding(
    out: &mut Vec<Finding>,
    code: &'static str,
    path: impl Into<String>,
    message: impl Into<String>,
) {
    let path = path.into();
    let parts: Vec<_> = path.split('/').collect();
    let wave = parts
        .get(1)
        .filter(|s| s.starts_with("wave"))
        .copied()
        .unwrap_or("")
        .to_owned();
    let slot = parts
        .get(3)
        .filter(|s| matches!(**s, "slots" | "candidates"))
        .and_then(|_| parts.get(4))
        .copied()
        .unwrap_or("")
        .to_owned();
    let item = parts
        .iter()
        .position(|s| *s == "drop")
        .and_then(|i| parts.get(i + 1))
        .copied()
        .unwrap_or("")
        .to_owned();
    out.push(Finding {
        severity: "error",
        code,
        path,
        message: message.into(),
        wave,
        slot,
        item,
        source: "structure",
    });
}

pub(super) fn keys(
    out: &mut Vec<Finding>,
    object: &Map<String, Value>,
    expected: &[&str],
    path: &str,
    missing: &'static str,
    unknown: &'static str,
) {
    for field in expected {
        if !object.contains_key(*field) {
            finding(
                out,
                missing,
                format!("{path}/{field}"),
                format!("必須項目がありません: {field}"),
            );
        }
    }
    for field in object.keys() {
        if !expected.contains(&field.as_str()) {
            finding(
                out,
                unknown,
                format!("{path}/{field}"),
                format!("未対応項目: {field}"),
            );
        }
    }
}
