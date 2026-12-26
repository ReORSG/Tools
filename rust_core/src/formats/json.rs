//! Strict JSON with exact numeric lexemes and duplicate-key checks.
use serde_json::{Map, Value};
pub const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 128;
struct Parser<'a> {
    s: &'a str,
    i: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.s.as_bytes().get(self.i).copied()
    }
    fn ws(&mut self) {
        while self
            .peek()
            .is_some_and(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.i += 1;
        }
    }
    fn take(&mut self, b: u8) -> Result<(), String> {
        self.ws();
        if self.peek() == Some(b) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("JSON expected {} at {}", b as char, self.i))
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.ws();
        let start = self.i;
        self.take(b'"')?;
        loop {
            match self.peek() {
                None => return Err("Unterminated JSON string".into()),
                Some(b'\\') => {
                    self.i += 1;
                    if self.peek().is_none() {
                        return Err("Unterminated escape".into());
                    }
                    self.i += 1;
                }
                Some(b'"') => {
                    self.i += 1;
                    break;
                }
                _ => self.i += 1,
            }
        }
        serde_json::from_str(&self.s[start..self.i]).map_err(|e| e.to_string())
    }
    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("JSON depth limit exceeded".into());
        }
        self.ws();
        match self.peek() {
            Some(b'{') => {
                self.i += 1;
                self.ws();
                let mut o = Map::new();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(Value::Object(o));
                }
                loop {
                    let key = self.string()?;
                    self.take(b':')?;
                    let v = self.value(depth + 1)?;
                    if o.insert(key, v).is_some() {
                        return Err("duplicate JSON key".into());
                    }
                    self.ws();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        break;
                    }
                    self.take(b',')?;
                }
                Ok(Value::Object(o))
            }
            Some(b'[') => {
                self.i += 1;
                self.ws();
                let mut a = vec![];
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Value::Array(a));
                }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        break;
                    }
                    self.take(b',')?;
                }
                Ok(Value::Array(a))
            }
            Some(b'"') => self.string().map(Value::String),
            Some(b'-' | b'0'..=b'9' | b't' | b'f' | b'n') => {
                let start = self.i;
                while self
                    .peek()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
                {
                    self.i += 1;
                }
                serde_json::from_str(&self.s[start..self.i]).map_err(|e| e.to_string())
            }
            _ => Err(format!("Invalid JSON at {}", self.i)),
        }
    }
}
pub fn parse(raw: &[u8], max_bytes: usize) -> Result<Value, String> {
    if raw.len() > max_bytes.min(MAX_JSON_BYTES) {
        return Err("JSON size limit exceeded".into());
    }
    let s = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    let s = s.strip_prefix('\u{feff}').unwrap_or(s);
    let mut p = Parser { s, i: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.i != s.len() {
        return Err("Trailing JSON data".into());
    }
    Ok(v)
}
