use scene_logic::asset::{AssetPath, PathUse, TextureStorage};
use scene_logic::atlas::{
    AtlasTexture, ParticleTextureError, TextureError, atlas_page_names,
    particle_external_texture_path, particle_texture, plist_frame_geometry, plist_texture,
};
use scene_logic::plist::{Value as Plist, binary, xml_tree};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::{self, Read};
use std::path::Path;
use std::rc::Rc;

const MAX_PLIST_BYTES: usize = 20 * 1024 * 1024;
const EMBEDDED_KEYS: &[&str] = &["textureImageData", "textureData", "imageData"];

pub fn particle_texture_path(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let name = request["name"]
        .as_str()
        .ok_or("Missing particle textureFileName")?;
    // Standalone inspection anchors at the plist directory. Scene diagnostics
    // supply the actual logical plist path so runtime root rules also apply.
    let (file, usage) = match request.get("plist") {
        Some(file) => (
            file.as_str().ok_or("Invalid particle plist path")?,
            PathUse::Runtime,
        ),
        None => ("./assets/emitter.plist", PathUse::Authoring),
    };
    let base = AssetPath::new(file, usage).map_err(|_| "Invalid particle plist path")?;
    let path = particle_external_texture_path(base, name, usage)
        .map_err(|_| "Invalid particle textureFileName")?;
    let checked = AssetPath::new(&path, usage).map_err(|_| "Invalid particle asset path")?;
    if usage == PathUse::Runtime && !checked.is_one_of(&["png", "jpg"]) {
        return Err("Unsupported Scene particle texture format".into());
    }
    if let Some(root) = request.get("root") {
        let root = Path::new(root.as_str().ok_or("Invalid particle asset directory")?)
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let matches = super::atlas::runtime_texture_matches(&root, &path).unwrap_or_default();
        return match matches.as_slice() {
            [] => Ok("null".into()),
            [relative] => serde_json::to_string(relative).map_err(|error| error.to_string()),
            _ => Err("Ambiguous Scene particle texture".into()),
        };
    }
    serde_json::to_string(checked.relative()).map_err(|error| error.to_string())
}

pub enum ReadMode {
    Document,
    Atlas,
    SceneAtlas,
}

pub fn decode_binary(input: impl Read, mode: ReadMode) -> io::Result<Value> {
    let mut bytes = Vec::new();
    input
        .take(MAX_PLIST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PLIST_BYTES {
        return Err(invalid("Binary plist size limit exceeded"));
    }
    let plist = binary(&bytes).map_err(invalid)?;
    output(&plist, bytes.len(), mode).map_err(invalid)
}

pub fn decode_xml(input: impl Read, mode: ReadMode) -> io::Result<Value> {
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
    output(&plist, bytes.len(), mode).map_err(invalid)
}

fn output(plist: &Plist, input_size: usize, mode: ReadMode) -> Result<Value, String> {
    let mut remaining = input_size + scene_logic::json::MAX_JSON_BYTES;
    if matches!(mode, ReadMode::Document) {
        return project(plist, &mut remaining, 0).map_err(str::to_owned);
    }
    if let Plist::Object(fields) = plist {
        match particle_texture(plist) {
            Ok(bytes) => {
                let mut document = fields.clone();
                document.insert(
                    "textureImageData".into(),
                    Rc::new(Plist::Data(bytes.into_owned())),
                );
                return Ok(
                    json!({"document":project(&Plist::Object(document), &mut remaining, 0)?,"embedded":null,"kind":"particle"}),
                );
            }
            Err(ParticleTextureError::MissingImage) => {
                return Ok(
                    json!({"document":project(plist, &mut remaining, 0)?,"embedded":null,"kind":"particle"}),
                );
            }
            Err(ParticleTextureError::InvalidParticle) => {}
            Err(_) => return Err("Invalid embedded particle image".into()),
        }
    }
    let is_atlas = matches!(plist, Plist::Object(fields) if matches!(
        fields.get("frames").map(AsRef::as_ref), Some(Plist::Object(_) | Plist::Array(_))
    ));
    let (frame_names, extent) = if is_atlas && matches!(mode, ReadMode::SceneAtlas) {
        let frames = plist_frame_geometry(plist)
            .map_err(|error| format!("Invalid Scene atlas frame geometry: {error:?}"))?;
        // Required image extent is the maximum packed right and bottom edge.
        let extent = frames.values().fold([0; 2], |[width, height], frame| {
            let [right, bottom] = frame.packed_extent();
            [width.max(right), height.max(bottom)]
        });
        (Some(frames.into_keys().collect::<Vec<_>>()), Some(extent))
    } else {
        (None, None)
    };
    if is_atlas && let Plist::Object(fields) = plist {
        let page_names = frame_names
            .as_ref()
            .map(|_| atlas_page_names(&fields["frames"]).collect::<Vec<_>>());
        let field = embedded_field(fields);
        let bytes = match (mode, &field) {
            (ReadMode::SceneAtlas, _) => atlas_embedded(plist)?,
            (_, Some((key, value, _))) => {
                let embedded = Plist::Object(BTreeMap::from([((*key).into(), Rc::clone(value))]));
                atlas_embedded(&embedded)?.map(|bytes| Cow::Owned(bytes.into_owned()))
            }
            _ => None,
        };
        let Some(bytes) = bytes else {
            return Ok(
                json!({"document":project(plist, &mut remaining, 0)?,"embedded":null,"kind":"atlas",
                    "frame_names":frame_names,"page_names":page_names,"extent":extent}),
            );
        };
        let (key, _, from_metadata) = field.ok_or("Embedded atlas image missing")?;
        let mut document = fields.clone();
        if from_metadata {
            if let Some(Plist::Object(metadata)) = document.get("metadata").map(AsRef::as_ref) {
                let mut metadata = metadata.clone();
                metadata.remove(key);
                document.insert("metadata".into(), Rc::new(Plist::Object(metadata)));
            }
        } else {
            document.remove(key);
        }
        charge(&mut remaining, bytes.len())?;
        let document = project(&Plist::Object(document), &mut remaining, 0)?;
        return Ok(
            json!({"document":document,"embedded":hex(bytes.as_ref()),"kind":"atlas",
            "frame_names":frame_names,"page_names":page_names,"extent":extent}),
        );
    }
    Ok(json!({"document":project(plist, &mut remaining, 0)?,"embedded":null,"kind":"unknown"}))
}

fn atlas_embedded(plist: &Plist) -> Result<Option<Cow<'_, [u8]>>, &'static str> {
    // The shared extractor only requires a path for external lookup.
    let placeholder = AssetPath::new("./assets/atlas.plist", PathUse::Authoring).unwrap();
    match plist_texture(
        plist,
        placeholder,
        Some(TextureStorage::Embedded),
        None,
        None,
    ) {
        Ok(AtlasTexture::Embedded(bytes)) => Ok(Some(bytes)),
        Err(TextureError::EmbeddedMissing) => Ok(None),
        _ => Err("Invalid embedded atlas image"),
    }
}

fn embedded_field(root: &BTreeMap<String, Rc<Plist>>) -> Option<(&'static str, &Rc<Plist>, bool)> {
    let metadata = match root.get("metadata").map(AsRef::as_ref) {
        Some(Plist::Object(metadata)) => Some((metadata, true)),
        _ => None,
    };
    metadata
        .into_iter()
        .chain([(root, false)])
        .find_map(|(fields, from_metadata)| {
            EMBEDDED_KEYS.iter().find_map(|&key| {
                let value = fields.get(key)?;
                match value.as_ref() {
                    Plist::Null => None,
                    Plist::String(text) if text.is_empty() => None,
                    _ => Some((key, value, from_metadata)),
                }
            })
        })
}

fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(hex, "{byte:02x}").expect("writing to String");
    }
    hex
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

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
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
            json!({"data":hex(bytes)})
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
