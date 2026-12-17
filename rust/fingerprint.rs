use scene_logic::fingerprint::{
    AssetRevision, DerivedInput, DerivedKind, Digest, ModelIdentity, RevisionImpact,
};
use serde_json::Value;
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
    let parameters = request.get("parameters").ok_or("Missing pose parameters")?;
    serde_json::from_value::<(String, u64, u64)>(parameters.clone())
        .map_err(|_| "Invalid pose parameters")?;
    let parameters = scene_logic::json::canonical_bytes(parameters.clone())
        .map_err(|error| error.to_string())?;
    let mut hex = String::new();
    DerivedInput {
        kind: DerivedKind::Pose,
        algorithm_version,
        source,
        dependencies: &dependencies,
        parameters: &parameters,
    }
    .write_preimage(|chunk| {
        for byte in chunk {
            write!(hex, "{byte:02x}").expect("writing to String");
        }
    })
    .map_err(|error| format!("{error:?}"))?;
    Ok(format!("\"{hex}\""))
}

pub fn animation_revision(input: &str) -> Result<String, String> {
    let [before, after]: [Value; 2] = scene_logic::json::parse(input)?;
    let (before_source, before_materials) = animation_revision_parts(&before)?;
    let (after_source, after_materials) = animation_revision_parts(&after)?;
    // The cache uses the complete ExportJson as its structure input.
    let revision = |source| ModelIdentity {
        fingerprint: source,
        structure_sha256: source,
    };
    let before = AssetRevision {
        structure: revision(before_source),
        materials: &before_materials,
    };
    let after = AssetRevision {
        structure: revision(after_source),
        materials: &after_materials,
    };
    serde_json::to_string(&match before.compare(&after) {
        RevisionImpact::Unchanged => "unchanged",
        RevisionImpact::MaterialsChanged(_) => "materials",
        RevisionImpact::StructureChanged => "structure",
    })
    .map_err(|error| error.to_string())
}

fn animation_revision_parts(
    value: &Value,
) -> Result<(Digest, BTreeMap<&str, Digest>), &'static str> {
    let source = digest(
        value["source"]
            .as_str()
            .ok_or("Missing animation source digest")?,
    )?;
    let materials = value["materials"]
        .as_object()
        .ok_or("Missing animation material digests")?
        .iter()
        .map(|(path, hash)| {
            Ok((
                path.as_str(),
                digest(hash.as_str().ok_or("Invalid material digest")?)?,
            ))
        })
        .collect::<Result<_, &str>>()?;
    Ok((source, materials))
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
