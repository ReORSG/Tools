use scene_logic::plist::{Value as Plist, binary, xml_tree};
use serde_json::{Value, json};
use std::rc::Rc;
use xml::reader::{EventReader, XmlEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Atlas,
    Particle,
    Unsupported,
}

pub fn kind(plist: &Plist) -> Kind {
    let Plist::Object(fields) = plist else {
        return Kind::Unsupported;
    };
    if matches!(
        fields.get("frames").map(AsRef::as_ref),
        Some(Plist::Object(_) | Plist::Array(_))
    ) {
        Kind::Atlas
    } else if ["emitterType", "maxParticles", "particleLifespan"]
        .iter()
        .all(|key| {
            fields
                .get(*key)
                .is_some_and(|value| !matches!(value.as_ref(), Plist::Null))
        })
    {
        Kind::Particle
    } else {
        Kind::Unsupported
    }
}

pub fn parse(bytes: &[u8]) -> Result<Rc<Plist>, String> {
    if bytes.starts_with(b"bplist") {
        return binary(bytes).map_err(str::to_owned);
    }
    let mut stack: Vec<Value> = Vec::new();
    let mut root = None;
    for event in EventReader::new(bytes) {
        match event.map_err(|e| e.to_string())? {
            XmlEvent::StartElement { name, .. } => {
                if stack.len() >= 128 || name.namespace.is_some() {
                    return Err("Invalid plist XML element".into());
                }
                stack.push(json!({"tag":name.local_name,"text":"","children":[]}));
            }
            XmlEvent::Characters(text) | XmlEvent::CData(text) | XmlEvent::Whitespace(text) => {
                if let Some(node) = stack.last_mut() {
                    let previous = node["text"].as_str().unwrap_or_default();
                    node["text"] = json!(format!("{previous}{text}"));
                }
            }
            XmlEvent::EndElement { .. } => {
                let node = stack.pop().ok_or("Invalid XML plist nesting")?;
                if let Some(parent) = stack.last_mut() {
                    parent["children"]
                        .as_array_mut()
                        .ok_or("Invalid XML plist children")?
                        .push(node);
                } else if root.replace(node).is_some() {
                    return Err("Multiple plist roots".into());
                }
            }
            _ => {}
        }
    }
    let root = root.ok_or("Missing plist root")?;
    let values = root["children"].as_array().ok_or("Invalid plist root")?;
    if root["tag"] != "plist" || values.len() != 1 {
        return Err("Invalid plist root".into());
    }
    xml_tree(&values[0]).map_err(str::to_owned)
}
