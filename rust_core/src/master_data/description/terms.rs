use regex::{Captures, Regex};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) const POWER: &[&str] = &[
    "小",
    "中",
    "大",
    "特大",
    "超特大",
    "極大",
    "超極大",
    "超超極大",
];

pub(super) const PROB: &[&str] = &["低", "中", "高", "超高", "超超高"];

pub(super) const MAX_DESCRIPTION: usize = 16384;
// All callers use fixed authored patterns; each thread compiles each pattern once.
thread_local! {
    static STATIC_PATTERNS: RefCell<HashMap<&'static str, Arc<Regex>>> = RefCell::new(HashMap::new());
}

pub(super) fn re(s: &'static str) -> Arc<Regex> {
    STATIC_PATTERNS.with_borrow_mut(|patterns| {
        patterns
            .entry(s)
            .or_insert_with(|| Arc::new(Regex::new(s).expect("static description pattern")))
            .clone()
    })
}

pub(super) fn has(s: &str, p: &'static str) -> bool {
    re(p).is_match(s)
}

pub(super) fn cap<'a>(c: &Captures<'a>, n: usize) -> &'a str {
    c.get(n).map_or("", |m| m.as_str())
}

pub(super) fn level(s: &str, ls: &[&str]) -> usize {
    ls.iter().position(|x| *x == s).map_or(0, |i| i + 1)
}

pub(super) fn attr(s: &str) -> &str {
    match s {
        "斬" => "SLASH",
        "打" => "STRIKE",
        "突" => "PIERCE",
        "遠" => "RANGED",
        _ => "UNKNOWN",
    }
}

pub(super) fn stat(s: &str) -> &str {
    if has(s, "攻撃力[・･]防御力") {
        "ATK_DEF"
    } else if s.contains("攻撃力") {
        "ATK"
    } else if s.contains("防御力") {
        "DEF"
    } else {
        ""
    }
}
