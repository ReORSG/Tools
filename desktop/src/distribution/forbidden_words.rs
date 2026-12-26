use std::{
    fs,
    io::{self, Cursor, Read, Write},
    path::Path,
};
use tools_core::forbidden_words::{Dictionary, Rule, Scope, Source};
use tools_platform::{path, read, write};
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const PATH: &str = "out/forbidden_words/rule.zip";
const ENTRY: &str = "rules.json";

pub struct Editor {
    pub source: Source,
    original: Source,
    digest: Option<String>,
}

impl Editor {
    pub fn open(root: &Path) -> Result<Self, String> {
        let target = path::resolve(root, PATH, false).map_err(|error| error.to_string())?;
        let (source, digest) = match fs::metadata(target) {
            Ok(_) => {
                let bytes =
                    read::read_at(root, PATH, read::MAX_READ).map_err(|error| error.to_string())?;
                (decode(&bytes)?, Some(read::digest(&bytes)))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Source::empty(), None),
            Err(error) => return Err(error.to_string()),
        };
        Ok(Self {
            original: source.clone(),
            source,
            digest,
        })
    }

    pub fn dirty(&self) -> bool {
        self.source != self.original
    }

    pub fn add(&mut self) -> Result<u32, String> {
        let id = self
            .source
            .last_rule_id
            .checked_add(1)
            .ok_or("ルールIDが上限に達しています。")?;
        self.source.last_rule_id = id;
        self.source.rules.push(Rule {
            id,
            word: String::new(),
            scopes: vec![Scope::PlayerName],
        });
        Ok(id)
    }

    pub fn compile(&self) -> Result<Dictionary<u32>, String> {
        compile(&self.source)
    }

    pub fn save(&mut self, root: &Path) -> Result<bool, String> {
        let mut next = self.source.clone();
        next.sort();
        if self.digest.is_some() && self.original == next {
            return Ok(false);
        }
        if self.digest.is_some() {
            next.dictionary_version = self
                .original
                .dictionary_version
                .checked_add(1)
                .ok_or("辞書版が上限に達しています。")?;
        }
        compile(&next)?;
        let bytes = encode(&next)?;
        write::atomic_write(
            root,
            PATH,
            &bytes,
            write::WritePolicy::Authored {
                expected: self.digest.as_deref(),
                overwrite: self.digest.is_some(),
            },
        )
        .map_err(|error| error.to_string())?;
        self.digest = Some(read::digest(&bytes));
        self.original = next.clone();
        self.source = next;
        Ok(true)
    }
}

fn compile(source: &Source) -> Result<Dictionary<u32>, String> {
    source
        .compile()
        .map_err(|error| format!("禁止語辞書が不正です。{error:?}"))
}

fn encode(source: &Source) -> Result<Vec<u8>, String> {
    let json = serde_json::to_vec(source).map_err(|_| "ルールのJSONを作成できません。")?;
    if json.len() > read::MAX_READ {
        return Err("ルールのJSONがサイズ上限を超えています。".into());
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);
    zip.start_file(ENTRY, options)
        .map_err(|error| error.to_string())?;
    zip.write_all(&json).map_err(|error| error.to_string())?;
    zip.finish()
        .map(Cursor::into_inner)
        .map_err(|error| error.to_string())
}

fn decode(bytes: &[u8]) -> Result<Source, String> {
    let invalid_zip = "禁止語辞書のZIPが不正です。";
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid_zip)?;
    if zip.len() != 1 {
        return Err(invalid_zip.into());
    }
    let entry = zip.by_index(0).map_err(|_| invalid_zip)?;
    if entry.name_raw() != ENTRY.as_bytes()
        || !entry.is_file()
        || entry.is_symlink()
        || entry.compression() != CompressionMethod::Deflated
        || entry.size() > read::MAX_READ as u64
    {
        return Err(invalid_zip.into());
    }
    let mut json = Vec::new();
    entry
        .take(read::MAX_READ as u64 + 1)
        .read_to_end(&mut json)
        .map_err(|_| invalid_zip)?;
    if json.len() > read::MAX_READ {
        return Err(invalid_zip.into());
    }
    let mut source: Source =
        serde_json::from_slice(&json).map_err(|_| "禁止語辞書のJSONが不正です。")?;
    compile(&source)?;
    source.sort();
    Ok(source)
}
