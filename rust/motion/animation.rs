use super::animation_particles::ParticleTrack;
use scene_logic::animation::{
    Bone, DrawProperties, Keyframe, Timeline, TimelinePolicy, Transform, blend_factors, frame_at,
    keyframe_order, pose_at,
};
use scene_logic::asset::{AssetPath, PathUse};
use scene_logic::export::{
    Catalog, ExportDocument, ExportError, Kind, Sprite, SpriteIndex, armature_duration, classify,
};
use std::collections::BTreeSet;

pub const EXPORT_JSON_LIMIT: usize = 20_000_000;
pub const MOTION_EXPORT_LIMIT: usize = 24 * 1024 * 1024;

pub fn movement_layouts(input: &str) -> Result<String, String> {
    let movements: Vec<(f64, Vec<Vec<f64>>)> = serde_json::from_value(
        scene_logic::json::parse_value_with_limit(input, MOTION_EXPORT_LIMIT)?,
    )
    .map_err(|error| error.to_string())?;
    let layouts: Vec<_> = movements
        .into_iter()
        .map(|(duration, timelines)| {
            let mut latest = 0.0_f64;
            let order = timelines
                .iter()
                .map(|frames| {
                    let indices = keyframe_order(frames, TimelinePolicy::LegacyExport)
                        .map_err(|error| format!("{error:?}"))?;
                    if let Some(&last) = indices.last() {
                        latest = latest.max(frames[last]);
                    }
                    Ok(indices)
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok((armature_duration(duration, latest), order))
        })
        .collect::<Result<Vec<_>, String>>()?;
    serde_json::to_string(&layouts).map_err(|error| error.to_string())
}

pub fn sprite_bounds(input: &str) -> Result<String, String> {
    use scene_logic::animation::{SpriteGeometry, sprite_bounds};
    use scene_logic::geometry::Affine;
    use scene_logic::uv::TextureSize;

    type SpriteInput = ([f64; 6], [u32; 2], [f64; 2]);
    let sprites: Vec<SpriteInput> = scene_logic::json::parse(input)?;
    let geometry = sprites
        .into_iter()
        .map(|(matrix, [width, height], pivot)| {
            let size = TextureSize::new(width, height).ok_or("Invalid animation texture size")?;
            SpriteGeometry::new(Affine(matrix), size, pivot, 1.0, 0)
                .map_err(|_| "Invalid animation sprite geometry")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let bounds = sprite_bounds(geometry.into_iter().flatten())
        .map_err(|_| "Invalid animation sprite bounds")?
        .map(|rect| {
            let [x, y] = rect.origin;
            let [width, height] = rect.size;
            // The adapter uses minimum and maximum coordinates for camera framing.
            [x, y, x + width, y + height]
        });
    serde_json::to_string(&bounds).map_err(|error| error.to_string())
}

pub enum ExportJsonOutput {
    Document,
    Family,
    Classified,
}

pub fn read_exportjson(input: &str, output: ExportJsonOutput) -> Result<String, String> {
    let document = parsed_exportjson(input, EXPORT_JSON_LIMIT)?;
    let family = match document.kind() {
        Kind::Armature => "armature",
        Kind::Widget => "ui",
    };
    match output {
        ExportJsonOutput::Document => Ok(document.raw().to_string()),
        ExportJsonOutput::Family => Ok(serde_json::json!(family).to_string()),
        ExportJsonOutput::Classified => {
            Ok(serde_json::json!({"family":family,"document":document.raw()}).to_string())
        }
    }
}

fn parsed_exportjson(input: &str, limit: usize) -> Result<ExportDocument, String> {
    let document = ExportDocument::parse(input.as_bytes(), limit)
        .map_err(|error| format!("Invalid ExportJson: {error:?}"))?;
    if document.kind() == Kind::Widget && !document.raw()["widgetTree"].is_object() {
        return Err("Unsupported ExportJson structure".into());
    }
    Ok(document)
}

pub fn exportjson_references(input: &str) -> Result<String, String> {
    let document = parsed_exportjson(input, EXPORT_JSON_LIMIT)?;
    serde_json::to_string(&declared_references(&document)?).map_err(|error| error.to_string())
}

pub fn runtime_exportjson_references(input: &str) -> Result<String, String> {
    let (name, body) = input
        .split_once('\n')
        .ok_or("Missing ExportJson filename")?;
    let filename: String = scene_logic::json::parse(name)?;
    let path = format!("./assets/{filename}");
    let base =
        AssetPath::new(&path, PathUse::Runtime).map_err(|_| "Invalid ExportJson filename")?;
    let document = parsed_exportjson(body, EXPORT_JSON_LIMIT)?;
    serde_json::to_string(&export_references(&document, base, true)?)
        .map_err(|error| error.to_string())
}

pub fn motion_exportjson(input: &str) -> Result<String, String> {
    let document = parsed_exportjson(input, MOTION_EXPORT_LIMIT)?;
    if document.kind() != Kind::Armature {
        return Err("ExportJson 1.x の Armature が必要です。".into());
    }
    Ok(serde_json::json!({"document": document.raw(), "references": declared_references(&document)?}).to_string())
}

fn declared_references(document: &ExportDocument) -> Result<Vec<String>, String> {
    // The host resolves the paths separately against its actual material root.
    let base = AssetPath::new("./assets/source.ExportJson", PathUse::Authoring).unwrap();
    export_references(document, base, false)
}

fn export_references(
    document: &ExportDocument,
    base: AssetPath<'_>,
    include_inferred_atlas: bool,
) -> Result<Vec<String>, String> {
    let catalog = Catalog::new(base, []).map_err(|error| format!("{error:?}"))?;
    let dependencies = document
        .dependencies(base, &catalog)
        .map_err(|error| format!("Invalid ExportJson dependency: {error:?}"))?;
    let mut references = dependencies
        .atlases
        .into_iter()
        .filter(|dependency| include_inferred_atlas || !dependency.inferred)
        // Client opens the atlas texture through the plist when no image is declared.
        .chain(
            dependencies
                .images
                .into_iter()
                .filter(|dependency| !dependency.inferred),
        )
        .map(|dependency| dependency.reference)
        .collect::<Vec<_>>();
    let mut seen: BTreeSet<_> = references.iter().cloned().collect();
    references.extend(dependencies.particles.into_iter().filter_map(|dependency| {
        seen.insert(dependency.reference.clone())
            .then_some(dependency.reference)
    }));
    Ok(references)
}

fn dependency_path(value: &serde_json::Value) -> Result<AssetPath<'_>, &'static str> {
    let path = value.as_str().ok_or("Invalid dependency path")?;
    AssetPath::new(path, PathUse::Authoring).map_err(|_| "Invalid dependency path")
}

pub fn dependencies(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let base = request["base"].as_str().ok_or("Invalid animation path")?;
    let base = AssetPath::new(base, PathUse::Authoring).map_err(|_| "Invalid animation path")?;
    let paths = request["paths"]
        .as_array()
        .ok_or("Invalid dependency paths")?
        .iter()
        .map(dependency_path)
        .collect::<Result<Vec<_>, _>>()?;
    let runtime = request["runtime"].as_bool().unwrap_or_default();
    let candidates = paths.into_iter().filter(|path| {
        if !runtime {
            return true;
        }
        // Tools wraps project paths to preserve the catalog's parent search tier.
        let relative = path
            .relative()
            .strip_prefix("workspace/root/")
            .unwrap_or(path.relative());
        let logical = format!("./assets/{relative}");
        AssetPath::new(&logical, PathUse::Runtime)
            .is_ok_and(|path| path.is_one_of(&["png", "jpg", "plist"]))
    });
    let catalog = Catalog::new(base, candidates).map_err(|error| format!("{error:?}"))?;
    let references = request["references"]
        .as_array()
        .ok_or("Invalid animation references")?;
    let results: Vec<_> = references
        .iter()
        .map(|value| {
            let Some(reference) = value.as_str() else {
                return serde_json::json!({"error":"InvalidReference"});
            };
            match catalog.resolve(reference) {
                Ok(path) => serde_json::json!({"path":path.map(AssetPath::relative)}),
                Err(error) => serde_json::json!({"error":format!("{error:?}")}),
            }
        })
        .collect();
    Ok(serde_json::json!(results).to_string())
}

pub fn armature_companion_names(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let stem = request["stem"]
        .as_str()
        .ok_or("Invalid Armature export stem")?;
    serde_json::to_string(&scene_logic::export::armature_companion_names(stem))
        .map_err(|error| error.to_string())
}

pub fn ambiguous_sprites(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let pages = request.as_array().ok_or("Invalid sprite pages")?;
    let identities: Vec<_> = (0..pages.len())
        .map(|index| format!("./assets/{index}.plist"))
        .collect();
    let mut names = BTreeSet::new();
    let mut sprites = Vec::new();
    let mut scoped_names = Vec::new();
    for (page, identity) in pages.iter().zip(&identities) {
        let atlas =
            AssetPath::new(identity, PathUse::Runtime).map_err(|_| "Invalid atlas identity")?;
        let mut page_names = BTreeSet::new();
        for name in page.as_array().ok_or("Invalid sprite page")? {
            // Tools supplies the preview's normalized names with a synthetic
            // extension so an authored dot within a name remains significant.
            let frame = name
                .as_str()
                .filter(|name| name.ends_with(".png") && name.len() > 4)
                .ok_or("Invalid sprite name")?;
            names.insert(frame);
            page_names.insert(frame);
            sprites.push(Sprite { atlas, frame });
        }
        scoped_names.push((atlas, page_names));
    }
    let index = SpriteIndex::new(sprites);
    let ambiguous = |names: BTreeSet<&str>, scope| {
        names
            .into_iter()
            .filter(|name| index.resolve(name, scope) == Err(ExportError::AmbiguousSprite))
            .map(|name| {
                name.strip_suffix(".png")
                    .expect("validated sprite suffix")
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };
    let scoped: Vec<_> = scoped_names
        .into_iter()
        .map(|(atlas, names)| ambiguous(names, Some(atlas)))
        .collect();
    Ok(serde_json::json!({"overall":ambiguous(names, None),"pages":scoped}).to_string())
}

pub fn classify_exportjson(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let armature = request["armature"]
        .as_bool()
        .ok_or("Invalid armature presence")?;
    let widget = request["widget"]
        .as_bool()
        .ok_or("Invalid widget presence")?;
    match classify(armature, widget) {
        Ok(Kind::Armature) => Ok(r#""armature""#.to_owned()),
        Ok(Kind::Widget) => Ok(r#""ui""#.to_owned()),
        Err(ExportError::AmbiguousKind) => {
            Err("Armature と Widget の両方が指定されています。".into())
        }
        Err(_) => Err("armature_data または widgetTree を持つ ExportJson が必要です。".into()),
    }
}

pub fn raster_frames(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let integer = |key: &str| {
        request[key]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
    };
    let start = integer("start").ok_or("Invalid animation start frame")?;
    let count = integer("count")
        .filter(|count| (1..=12).contains(count))
        .ok_or("Invalid animation frame count")?;
    let end = start
        .checked_add(count)
        .filter(|end| *end <= 50_001)
        .ok_or("Invalid animation frame range")?;
    let duration = request["duration"]
        .as_u64()
        .ok_or("Invalid animation duration")?
        .min(u64::from(end)) as u32;
    let frames = (start..end)
        .map(|frame| {
            // A raster request names a frame explicitly and holds the final frame.
            // Treat the requested index as seconds at 1 fps to avoid float round-trips.
            frame_at(f64::from(frame), 1.0, duration, false).map_err(|error| format!("{error:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{frames:?}"))
}

// OpenGL blend factors occupy 0, 1 and 768 through 776. This sentinel
// lets the rasterizer defer validation errors until a sprite uses the key.
const INVALID_BONE_BLEND: [u16; 2] = [u16::MAX; 2];

fn bone_layout(parents: &[serde_json::Value]) -> Result<Vec<(usize, Option<usize>)>, String> {
    let records = parents
        .iter()
        .enumerate()
        .map(|(index, parent)| {
            let parent = if parent.is_null() {
                String::new()
            } else {
                let parent = parent
                    .as_u64()
                    .and_then(|value| usize::try_from(value).ok())
                    .filter(|&value| value < parents.len())
                    .ok_or("Invalid bone parent")?;
                parent.to_string()
            };
            Ok(serde_json::json!({"name":index.to_string(), "parent":parent}))
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let document = ExportDocument::from_value(serde_json::json!({
        "armature_data":[{"name":"preview", "bone_data":records}]
    }))
    .map_err(|error| format!("{error:?}"))?;
    let skeleton = document
        .skeleton("preview")
        .map_err(|error| format!("{error:?}"))?;
    Ok(skeleton
        .bones
        .iter()
        .map(|bone| (bone.source_index, bone.parent))
        .collect())
}

pub fn bone_draws(input: &str) -> Result<String, String> {
    let request = scene_logic::json::parse_value(input)?;
    let parents = request["parents"]
        .as_array()
        .ok_or("Invalid bone parents")?;
    let tracks = request["tracks"]
        .as_array()
        .filter(|tracks| tracks.len() == parents.len())
        .ok_or("Invalid bone tracks")?;
    let frames = request["frames"]
        .as_array()
        .filter(|frames| (1..=12).contains(&frames.len()))
        .ok_or("Invalid pose batch")?;
    let particles = tracks
        .iter()
        .map(ParticleTrack::parse)
        .collect::<Result<Vec<_>, _>>()?;
    let keys = tracks
        .iter()
        .map(bone_keys)
        .collect::<Result<Vec<_>, _>>()?;
    let layout = bone_layout(parents)?;
    let bones = layout
        .iter()
        .map(|&(source, parent)| {
            let track = &tracks[source];
            Ok(Bone {
                parent,
                rest: bone_transform(&track["rest"])?,
                display: bone_display(track)?,
                timeline: Timeline::from_legacy_export(&keys[source])
                    .map_err(|error| format!("{error:?}"))?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let draws = frames
        .iter()
        .map(|frame| {
            let authored_frame = frame
                .as_f64()
                .filter(|frame| frame.is_finite())
                .ok_or("Invalid bone frame")?;
            let evaluated =
                pose_at(&bones, authored_frame).map_err(|error| format!("{error:?}"))?;
            let mut draws = evaluated
                .into_iter()
                .zip(&bones)
                .zip(&layout)
                .map(|((bone, input), &(source, _))| {
                    let track = &tracks[source];
                    let particles = &particles[source];
                    if bone.matrix.0.iter().any(|value| !value.is_finite()) {
                        return Err("Non-finite bone matrix".to_owned());
                    }
                    // Quantize interpolated 8-bit channels using the Python ties-to-even rule.
                    let color =
                        input
                            .timeline
                            .sample_at(authored_frame)
                            .map_or([255; 4], |sample| {
                                sample.color.map(|channel| {
                                    channel.round_ties_even().clamp(0.0, 255.0) as u8
                                })
                            });
                    let blend = (bone.draw.blend != INVALID_BONE_BLEND).then_some(bone.draw.blend);
                    let skin = bone
                        .display
                        .and_then(|index| track["skins"].get(index as usize))
                        .filter(|skin| !skin.is_null());
                    let sprite = skin
                        .map(bone_transform)
                        .transpose()?
                        .map(|skin| bone.matrix.compose(skin.matrix()).0);
                    if sprite.iter().flatten().any(|value| !value.is_finite()) {
                        return Err("Non-finite sprite matrix".to_owned());
                    }
                    let particles = particles
                        .as_ref()
                        .map(|track| track.sample(authored_frame, &bone, color))
                        .transpose()?
                        .unwrap_or_default();
                    Ok((
                        source,
                        (
                            bone.matrix.0,
                            color,
                            bone.display,
                            bone.draw.z,
                            blend,
                            sprite,
                            particles,
                        ),
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            // The caller binds draws to its original bone registry order.
            draws.sort_by_key(|(source, _)| *source);
            Ok(draws.into_iter().map(|(_, draw)| draw).collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>, String>>()?;
    serde_json::to_string(&draws).map_err(|error| error.to_string())
}

fn bone_transform(components: &serde_json::Value) -> Result<Transform, &'static str> {
    let pair = |i: usize| Some([components[i].as_f64()?, components[i + 1].as_f64()?]);
    Ok(Transform {
        position: pair(0).ok_or("Invalid bone position")?,
        scale: pair(2).ok_or("Invalid bone scale")?,
        skew: pair(4).ok_or("Invalid bone skew")?,
    })
}

fn bone_keys(track: &serde_json::Value) -> Result<Vec<Keyframe>, &'static str> {
    track["keys"]
        .as_array()
        .ok_or("Invalid bone keys")?
        .iter()
        .map(|entry| {
            Ok(Keyframe {
                frame: entry["frame"].as_f64().ok_or("Invalid bone key time")?,
                transform: bone_transform(&entry["transform"])?,
                tween: entry["tween"].as_f64(),
                color: bone_color(entry)?,
                display: Some(bone_display(entry)?),
                draw: DrawProperties {
                    z: entry["z"].as_f64().ok_or("Invalid bone depth")?,
                    blend: bone_blend(entry)?,
                },
            })
        })
        .collect()
}

fn bone_color(key: &serde_json::Value) -> Result<[f64; 4], &'static str> {
    let mut color = [0.0; 4];
    for (index, channel) in color.iter_mut().enumerate() {
        *channel = key["color"][index].as_f64().ok_or("Invalid bone color")?;
    }
    Ok(color)
}

fn bone_display(entry: &serde_json::Value) -> Result<i32, &'static str> {
    entry["display"]
        .as_i64()
        .and_then(|index| i32::try_from(index).ok())
        .ok_or("Invalid bone display")
}

fn bone_blend(entry: &serde_json::Value) -> Result<[u16; 2], &'static str> {
    let blend = &entry["blend"];
    if blend.is_null() {
        return Ok(INVALID_BONE_BLEND);
    }
    let factors = blend
        .as_array()
        .filter(|pair| pair.len() == 2)
        .ok_or("Invalid bone blend factor")?;
    Ok(factors[0]
        .as_f64()
        .zip(factors[1].as_f64())
        .and_then(|(source, destination)| blend_factors(source, destination))
        .unwrap_or(INVALID_BONE_BLEND))
}
