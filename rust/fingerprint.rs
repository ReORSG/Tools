use scene_logic::fingerprint::{DerivedInput, DerivedKind, Digest};
use std::collections::BTreeMap;
use std::fmt::Write;

pub fn pose_preimage(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let source = digest(
        request["source"]
            .as_str()
            .ok_or("Missing pose source digest")?,
    )?;
    let dependencies = request["dependencies"]
        .as_object()
        .ok_or("Missing pose dependencies")?
        .iter()
        .map(|(name, value)| {
            Ok((
                name.as_str(),
                digest(value.as_str().ok_or("Invalid pose dependency digest")?)?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let algorithm_version = request["version"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or("Invalid pose algorithm version")?;
    let parameters = request["parameters"]
        .as_str()
        .ok_or("Missing pose parameters")?;
    let mut hex = String::new();
    DerivedInput {
        kind: DerivedKind::Pose,
        algorithm_version,
        source,
        dependencies: &dependencies,
        parameters: parameters.as_bytes(),
    }
    .write_preimage(|chunk| {
        for byte in chunk {
            write!(hex, "{byte:02x}").expect("writing to String");
        }
    })
    .map_err(|error| format!("{error:?}"))?;
    Ok(format!("\"{hex}\""))
}

pub(crate) fn digest(value: &str) -> Result<Digest, &'static str> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 digest");
    }
    let mut result = [0; 32];
    for (index, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| "Invalid SHA-256 digest")?;
    }
    Ok(result)
}
