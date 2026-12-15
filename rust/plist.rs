use scene_logic::plist::{Value as Plist, binary};
use serde_json::{Value, json};
use std::fmt::Write;
use std::io::{self, Read};

const MAX_PLIST_BYTES: usize = 20 * 1024 * 1024;

pub fn decode(input: impl Read) -> io::Result<Value> {
    let mut bytes = Vec::new();
    input
        .take(MAX_PLIST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PLIST_BYTES {
        return Err(invalid("Binary plist size limit exceeded"));
    }
    let plist = binary(&bytes).map_err(invalid)?;
    let mut remaining = bytes.len() + scene_logic::json::MAX_JSON_BYTES;
    project(&plist, &mut remaining, 0).map_err(invalid)
}

fn invalid(error: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn project(plist: &Plist, remaining: &mut usize, depth: usize) -> Result<Value, &'static str> {
    if depth >= 128 {
        return Err("Binary plist projection nesting limit exceeded");
    }
    charge(remaining, 1)?;
    Ok(match plist {
        Plist::Null => Value::Null,
        Plist::Boolean(value) => json!(value),
        Plist::Integer(value) => json!(value),
        Plist::Real(value) => json!(value),
        Plist::Data(bytes) => {
            charge(remaining, bytes.len())?;
            let mut hex = String::with_capacity(bytes.len() * 2);
            for byte in bytes {
                write!(hex, "{byte:02x}").expect("writing to String");
            }
            json!({"data":hex})
        }
        Plist::String(text) => {
            charge(remaining, text.len())?;
            json!(text)
        }
        Plist::Array(values) => Value::Array(
            values
                .iter()
                .map(|value| project(value, remaining, depth + 1))
                .collect::<Result<_, _>>()?,
        ),
        Plist::Object(entries) => {
            let object: serde_json::Map<_, _> = entries
                .iter()
                .map(|(key, value)| {
                    charge(remaining, key.len())?;
                    Ok((key.clone(), project(value, remaining, depth + 1)?))
                })
                .collect::<Result<_, &'static str>>()?;
            // Wrap dictionaries so authored keys never collide with byte tags.
            json!({"object":object})
        }
    })
}

fn charge(remaining: &mut usize, count: usize) -> Result<(), &'static str> {
    *remaining = remaining
        .checked_sub(count)
        .ok_or("Binary plist projection size limit exceeded")?;
    Ok(())
}
