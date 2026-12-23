//! Pure catalog operations; filesystem existence and symlink checks belong to the host.
use crate::{masters, resource, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
pub const OFFLINE_ITEM_PATH: &str = "out/data/item/offline_item_master.csv";
pub const MASTER_ROOT: &str = "out/assets/data";
pub const FORMATION_PATH: &str = "out/assets/data/formation/formation.csv";
const KINDS: &[&str] = &["character", "skill", "ability", "tactics", "offline_item"];
pub fn relative_path(p: &str) -> bool {
    !p.split('/').any(|s| s.is_empty() || s == "." || s == "..")
        && !p.contains(['\\', ':'])
        && !p.chars().any(|c| (c as u32) < 32 || c as u32 == 127)
}
pub fn default_master_path(kind: &str) -> Result<String> {
    if !KINDS.contains(&kind) {
        return Err("Master種別不正".into());
    }
    Ok(if kind == "offline_item" {
        OFFLINE_ITEM_PATH.into()
    } else {
        format!("{MASTER_ROOT}/{kind}/{kind}_master.csv")
    })
}
pub fn browse_folders(kind: &str) -> Result<Vec<String>> {
    default_master_path(kind)?;
    Ok(if kind == "offline_item" {
        vec!["out/data/item".into()]
    } else {
        vec![format!("{MASTER_ROOT}/{kind}")]
    })
}
pub fn writable_master_path(kind: &str, p: &str) -> bool {
    if !KINDS.contains(&kind) || !relative_path(p) {
        return false;
    }
    if kind == "offline_item" {
        return p == OFFLINE_ITEM_PATH;
    }
    p.rsplit_once('/').is_some_and(|(parent, name)| {
        parent == format!("{MASTER_ROOT}/{kind}")
            && name
                .rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case("csv"))
    })
}
pub fn item_master(raw: Option<&[u8]>, selected: Option<&str>) -> Result<Value> {
    let path = selected.unwrap_or(OFFLINE_ITEM_PATH);
    if path != OFFLINE_ITEM_PATH {
        return Err("Offline Item Masterのパス不正".into());
    }
    let Some(raw) = raw else {
        if selected.is_some() {
            return Err("Offline Item CSVなし".into());
        }
        return Ok(json!({"found":false,"path":path,"items":{}}));
    };
    let rows = masters::parse_csv(masters::Kind::OfflineItem, raw)?;
    masters::validate_rows(masters::Kind::OfflineItem, &rows, &Default::default())?;
    let items: serde_json::Map<String, Value> = rows
        .into_iter()
        .map(|r| {
            (
                r[0].clone(),
                json!(if r[1].trim().is_empty() {
                    format!("Item #{}", r[0])
                } else {
                    r[1].clone()
                }),
            )
        })
        .collect();
    Ok(json!({"found":true,"path":path,"items":items}))
}
pub const ENEMY_DIRECTORY: &str = "assets/image/character/sprite";
#[derive(Serialize, Deserialize)]
pub struct FileMetadata {
    pub name: String,
    pub size: u64,
    pub is_file: bool,
    pub is_symlink: bool,
}
pub fn enemy_assets(files: &[FileMetadata], found: bool) -> Result<Value> {
    let mut entries = vec![];
    if found {
        for f in files {
            if f.is_symlink || !f.is_file || f.size > 32 * 1024 * 1024 || f.name.contains('/') {
                continue;
            }
            let low = f.name.to_ascii_lowercase();
            let Some(id) = low
                .strip_prefix("mini_")
                .and_then(|x| x.strip_suffix("_l.exportjson"))
                .and_then(|x| crate::canonical(x, 0, u32::MAX as u64).ok())
            else {
                continue;
            };
            entries.push((id, f.name.clone()));
            if entries.len() > 20_000 {
                return Err("敵素材件数上限超過".into());
            }
        }
    }
    entries.sort();
    let rows: Vec<_> = entries
        .into_iter()
        .map(|(id, name)| json!({"id":id,"name":name,"path":format!("{ENEMY_DIRECTORY}/{name}")}))
        .collect();
    Ok(json!({"directory":ENEMY_DIRECTORY,"found":found,"entries":rows}))
}
pub fn gacha_path(kind: &str, id: u32) -> Result<String> {
    if id != 0 || !["rare", "normal"].contains(&kind) {
        return Err("常設ID 0のみ編集可能".into());
    }
    Ok(format!("assets/gacha/gacha_{kind}_0.json"))
}
pub fn read_gacha(raw: Option<&[u8]>, kind: &str, id: u32) -> Result<Value> {
    let path = gacha_path(kind, id)?;
    let Some(raw) = raw else {
        return Ok(
            json!({"path":path,"exists":false,"sha256":null,"table":{"R":[],"SR":[],"SSR":[],"UR":[]}}),
        );
    };
    let table = crate::json::parse(raw, crate::gacha::MAX_TABLE_BYTES).map_err(|error| {
        if error == "duplicate JSON key" {
            "ガチャJSONのキーが重複しています。".to_owned()
        } else {
            format!("ガチャJSONを解析できません: {error}")
        }
    })?;
    if !table.as_object().is_some_and(|o| {
        o.len() == 4 && crate::gacha::RARITIES.iter().all(|r| table[*r].is_array())
    }) {
        return Err("ガチャJSON形式不正".into());
    }
    Ok(json!({"path":path,"exists":true,"sha256":resource::sha256(raw),"table":table}))
}
/// Python repr for the item-catalog revision. Printable Unicode is retained.
pub fn python_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() || c.is_whitespace() && c != ' ' => {
                let n = c as u32;
                if n < 256 {
                    out.push_str(&format!("\\x{n:02x}"));
                } else if n <= 65535 {
                    out.push_str(&format!("\\u{n:04x}"));
                } else {
                    out.push_str(&format!("\\U{n:08x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}
