//! Python csv strict-mode compatible text records and canonical export padding.
use crate::Result;
use encoding_rs::SHIFT_JIS;

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub fn decode(raw: &[u8], cp932: bool, limit: usize) -> Result<String> {
    if raw.len() > limit.min(MAX_BYTES) {
        return Err("CSV容量上限超過".into());
    }
    if let Ok(text) = std::str::from_utf8(raw) {
        return Ok(text.trim_start_matches('\u{feff}').to_owned());
    }
    if cp932 {
        let (text, _, errors) = SHIFT_JIS.decode(raw);
        if !errors {
            return Ok(text.into_owned());
        }
    }
    Err("CSVの文字コードはUTF-8または許可されたCP932が必要です".into())
}

/// Strict quoted fields, doubled quotes, CRLF/LF/CR, embedded newline.
/// Unquoted quotes are literal, as in Python csv.reader(strict=True).
pub fn parse(text: &str, limit: usize, max_rows: usize) -> Result<Vec<Vec<String>>> {
    parse_delimited(text, limit, max_rows, ',')
}
pub fn parse_delimited(
    text: &str,
    limit: usize,
    max_rows: usize,
    delimiter: char,
) -> Result<Vec<Vec<String>>> {
    parse_delimited_inner(text, limit, max_rows, delimiter, false)
}

pub fn parse_editor(text: &str, limit: usize, max_rows: usize) -> Result<Vec<Vec<String>>> {
    parse_delimited_inner(text, limit, max_rows, ',', true)
}

fn parse_delimited_inner(
    text: &str,
    limit: usize,
    max_rows: usize,
    delimiter: char,
    strict_quotes: bool,
) -> Result<Vec<Vec<String>>> {
    if ![',', '\t'].contains(&delimiter) {
        return Err("区切り文字不正".into());
    }
    if text.len() > limit {
        return Err("CSV容量上限超過".into());
    }
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let (mut quoted, mut closed, mut pending) = (false, false, false);
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() && !closed {
            quoted = true;
            pending = true;
        } else if ch == delimiter {
            row.push(std::mem::take(&mut field));
            closed = false;
            pending = true;
        } else if ch == '\r' || ch == '\n' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if pending || !row.is_empty() {
                row.push(std::mem::take(&mut field));
            }
            rows.push(std::mem::take(&mut row));
            closed = false;
            pending = false;
            if rows.len() > max_rows {
                return Err("CSV行数上限超過".into());
            }
        } else if closed || (strict_quotes && ch == '"') {
            return Err("CSV閉じ引用符の後に不正な文字があります".into());
        } else {
            field.push(ch);
            pending = true;
        }
    }
    if quoted {
        return Err("CSV引用符が閉じていません".into());
    }
    if pending || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    if rows.len() > max_rows {
        return Err("CSV行数上限超過".into());
    }
    Ok(rows)
}
pub fn columns(mut row: Vec<String>, header: &[&str], line: usize) -> Result<Vec<String>> {
    if row.len() < header.len() || row[header.len()..].iter().any(|s| !s.trim().is_empty()) {
        let detail = if row.len() < header.len() {
            format!("不足列: {}", header[row.len()..].join(", "))
        } else {
            let cells: Vec<_> = row
                .iter()
                .enumerate()
                .skip(header.len())
                .filter(|(_, value)| !value.trim().is_empty())
                .take(5)
                .map(|(index, value)| format!("{}列目={}", index + 1, diagnostic_value(value)))
                .collect();
            format!("仕様外の列に値があります: {}", cells.join(", "))
        };
        return Err(format!(
            "{line}行目: 期待{}列、実際{}列。{detail}。列順: {}",
            header.len(),
            row.len(),
            header.join(",")
        ));
    }
    row.truncate(header.len());
    Ok(row)
}

fn diagnostic_value(value: &str) -> String {
    let escaped = value
        .replace('\r', "\\r")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    let mut short: String = escaped.chars().take(90).collect();
    if short.len() < escaped.len() {
        short.push('…');
    }
    format!("「{short}」")
}
pub fn records(
    text: &str,
    header: &[&str],
    limit: usize,
    max_rows: usize,
    trim_header: bool,
) -> Result<Vec<Vec<String>>> {
    let rows = parse(text, limit, max_rows.saturating_add(1))?;
    let mut it = rows.into_iter();
    let h = columns(it.next().ok_or("CSVは空です")?, header, 1)?;
    for (index, (actual, expected)) in h.iter().zip(header).enumerate() {
        let actual = if trim_header {
            actual.trim()
        } else {
            actual.as_str()
        };
        if actual != *expected {
            return Err(format!(
                "CSVヘッダー不一致: {}列目 期待{}、実際{}。期待する列順: {}",
                index + 1,
                diagnostic_value(expected),
                diagnostic_value(actual),
                header.join(",")
            ));
        }
    }
    it.enumerate()
        .map(|(i, row)| columns(row, header, i + 2))
        .collect()
}
pub fn encode(
    header: &[&str],
    rows: &[Vec<String>],
    bom: bool,
    crlf: bool,
    limit: usize,
) -> Result<String> {
    let mut out = if bom {
        "\u{feff}".to_owned()
    } else {
        String::new()
    };
    let header = header.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for row in std::iter::once(&header).chain(rows) {
        for (i, cell) in row.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            if cell.contains([',', '"', '\r', '\n']) || (row.len() == 1 && cell.is_empty()) {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
            if out.len() > limit {
                return Err("CSV出力容量上限超過".into());
            }
        }
        out.push_str(if crlf { "\r\n" } else { "\n" });
        if out.len() > limit {
            return Err("CSV出力容量上限超過".into());
        }
    }
    Ok(out)
}
