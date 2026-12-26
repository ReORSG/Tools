use crate::{resource, Result};
use std::collections::BTreeMap;

pub(super) struct Sources<'a> {
    input: &'a BTreeMap<String, Vec<u8>>,
    revisions: BTreeMap<String, String>,
}

impl<'a> Sources<'a> {
    pub(super) fn new(input: &'a BTreeMap<String, Vec<u8>>) -> Self {
        Self {
            input,
            revisions: BTreeMap::new(),
        }
    }

    pub(super) fn contains(&self, path: &str) -> bool {
        self.input.contains_key(path)
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &'a str> {
        self.input.keys().map(String::as_str)
    }

    pub(super) fn read(&mut self, path: &str, limit: usize) -> Result<&'a Vec<u8>> {
        let (path, bytes) = self
            .input
            .get_key_value(path)
            .ok_or_else(|| format!("原本がありません: {path}"))?;
        if bytes.len() > limit {
            return Err(format!("原本サイズ上限超過: {path}"));
        }
        if !self.revisions.contains_key(path) {
            self.revisions.insert(path.clone(), resource::sha256(bytes));
        }
        Ok(bytes)
    }

    pub(super) fn into_revisions(self) -> BTreeMap<String, String> {
        self.revisions
    }
}
