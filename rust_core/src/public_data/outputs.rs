use super::ManifestEntry;
use crate::{resource, tool_catalog, Result};
use std::collections::{btree_map::Entry, BTreeMap};

struct Output {
    data: Vec<u8>,
    kind: Option<String>,
}

#[derive(Default)]
pub(super) struct Outputs(BTreeMap<String, Output>);

impl Outputs {
    pub(super) fn add(&mut self, path: &str, data: Vec<u8>, kind: Option<&str>) -> Result<()> {
        if !tool_catalog::relative_path(path) {
            return Err("公開出力先不正または重複".into());
        }
        let Entry::Vacant(entry) = self.0.entry(path.into()) else {
            return Err("公開出力先不正または重複".into());
        };
        entry.insert(Output {
            data,
            kind: kind.map(str::to_owned),
        });
        Ok(())
    }

    pub(super) fn manifest_entries(&self) -> Vec<ManifestEntry> {
        self.0
            .iter()
            .filter_map(|(path, output)| {
                Some(ManifestEntry {
                    path: path.clone(),
                    kind: output.kind.clone()?,
                    size_bytes: output.data.len(),
                    sha256: resource::sha256(&output.data),
                })
            })
            .collect()
    }

    pub(super) fn into_files(self) -> BTreeMap<String, Vec<u8>> {
        self.0
            .into_iter()
            .map(|(path, output)| (path, output.data))
            .collect()
    }
}
