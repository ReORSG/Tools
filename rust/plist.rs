use scene_logic::plist::{Value as Plist, binary, xml_tree};
use serde_json::{Value, json};
use std::fmt::Write;
use std::io::{self, Read};

const MAX_PLIST_BYTES: usize = 20 * 1024 * 1024;

pub fn decode_binary(input: impl Read) -> io::Result<Value> {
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

pub fn decode_xml(input: impl Read) -> io::Result<Value> {
    // Text is already decoded by the host. The transport adds child indices
    // and JSON quoting, while the host enforces the source plist byte limit.
    let limit = 4 * MAX_PLIST_BYTES;
    let mut bytes = Vec::new();
    input.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("XML plist adapter input size limit exceeded"));
    }
    let records: Vec<(String, String, Vec<usize>)> =
        serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    let tree = element_tree(records).map_err(invalid)?;
    let plist = xml_tree(&tree).map_err(invalid)?;
    let mut remaining = bytes.len() + scene_logic::json::MAX_JSON_BYTES;
    project(&plist, &mut remaining, 0).map_err(invalid)
}

fn element_tree(records: Vec<(String, String, Vec<usize>)>) -> Result<Value, &'static str> {
    const INVALID: &str = "Invalid XML plist adapter tree";
    let mut nodes = vec![None; records.len()];
    for (index, (tag, text, children)) in records.into_iter().enumerate().rev() {
        let mut depth = 0;
        let mut elements = Vec::with_capacity(children.len());
        for child in children {
            let (value, child_depth) =
                nodes.get_mut(child).and_then(Option::take).ok_or(INVALID)?;
            depth = depth.max(child_depth + 1);
            elements.push(value);
        }
        if depth > 128 {
            return Err("XML plist nesting limit exceeded");
        }
        let value = Value::Object(
            [
                ("tag".into(), Value::String(tag)),
                ("text".into(), Value::String(text)),
                ("children".into(), Value::Array(elements)),
            ]
            .into_iter()
            .collect(),
        );
        nodes[index] = Some((value, depth));
    }
    let mut nodes = nodes.into_iter();
    let Some(Some((Value::Object(mut root), _))) = nodes.next() else {
        return Err(INVALID);
    };
    if nodes.flatten().next().is_some() || root.get("tag").and_then(Value::as_str) != Some("plist")
    {
        return Err(INVALID);
    }
    let Some(Value::Array(mut elements)) = root.remove("children") else {
        return Err(INVALID);
    };
    if elements.len() != 1 {
        return Err(INVALID);
    }
    elements.pop().ok_or(INVALID)
}

fn invalid(error: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn project(plist: &Plist, remaining: &mut usize, depth: usize) -> Result<Value, &'static str> {
    if depth >= 128 {
        return Err("Plist projection nesting limit exceeded");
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
            Value::Object(
                [("object".into(), Value::Object(object))]
                    .into_iter()
                    .collect(),
            )
        }
    })
}

fn charge(remaining: &mut usize, count: usize) -> Result<(), &'static str> {
    *remaining = remaining
        .checked_sub(count)
        .ok_or("Plist projection size limit exceeded")?;
    Ok(())
}
