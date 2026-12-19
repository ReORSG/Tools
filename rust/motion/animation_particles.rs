use scene_logic::animation::{
    BonePose, Keyframe, Timeline,
    particle::{GravityEmitter, ParticleError},
};
use serde_json::Value;

type Draw = ([f64; 6], [u8; 4], [u16; 2]);

pub struct ParticleTrack {
    displays: Vec<Option<(GravityEmitter, [u32; 2])>>,
    keys: Vec<Keyframe>,
    default: i32,
}

impl ParticleTrack {
    pub fn parse(track: &Value) -> Result<Option<Self>, String> {
        let Some(input) = track.get("particles") else {
            return Ok(None);
        };
        let default = serde_json::from_value(input["default"].clone())
            .map_err(|error| format!("Invalid default particle display: {error}"))?;
        let displays = input["displays"]
            .as_array()
            .ok_or("Invalid particle displays")?
            .iter()
            .map(parse_display)
            .collect::<Result<Vec<_>, _>>()?;
        let keys: Vec<(f64, Option<i32>)> = serde_json::from_value(input["keys"].clone())
            .map_err(|error| format!("Invalid particle display keys: {error}"))?;
        let keys = keys
            .into_iter()
            .map(|(frame, display)| Keyframe {
                frame,
                display,
                transform: Default::default(),
                color: [255.0; 4],
                tween: None,
                draw: Default::default(),
            })
            .collect();
        Ok(Some(Self {
            displays,
            keys,
            default,
        }))
    }

    pub fn sample(&self, frame: f64, bone: &BonePose, tint: [u8; 4]) -> Result<Vec<Draw>, String> {
        let Some((emitter, texture)) = bone
            .display
            .and_then(|index| self.displays.get(index as usize))
            .and_then(Option::as_ref)
        else {
            return Ok(Vec::new());
        };
        let timeline =
            Timeline::from_legacy_export(&self.keys).map_err(|error| format!("{error:?}"))?;
        let particles = emitter
            .sample_visible(
                &timeline,
                self.default,
                self.displays.len(),
                frame,
                *texture,
                bone.matrix,
            )
            .map_err(|error| format!("Cannot sample particle emitter: {error:?}"))?;
        Ok(particles
            .into_iter()
            .map(|particle| {
                (
                    particle.matrix.0,
                    particle.modulated_color(tint),
                    particle.blend,
                )
            })
            .collect())
    }
}

fn parse_display(display: &Value) -> Result<Option<(GravityEmitter, [u32; 2])>, String> {
    if display.is_null() {
        return Ok(None);
    }
    match GravityEmitter::from_json(&display["settings"]) {
        Ok(emitter) => {
            let texture = serde_json::from_value(display["texture"].clone())
                .map_err(|error| format!("Invalid particle texture size: {error}"))?;
            Ok(Some((emitter, texture)))
        }
        Err(ParticleError::UnsupportedMode) => Ok(None),
        Err(error) => Err(format!("Invalid particle emitter: {error:?}")),
    }
}
