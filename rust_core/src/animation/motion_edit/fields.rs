//! Draft values have a wider range than publishable motion data.
use super::{
    preview::finish_preview,
    schema::{arr_mut, obj_mut},
    sequence::check_stage_arrays,
};
use crate::{motion, Result};
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_SAFE_INTEGER: i64 = crate::MAX_SAFE_COUNT as i64;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Field {
    Motion,
    Wait,
    Move,
    TargetX,
    TargetY,
    Speed,
    StartOn,
    Type,
    Label,
    Role,
    StageId,
    Anchor,
    Offset,
    Identifier,
}

#[derive(Deserialize)]
pub(crate) struct Input {
    index: usize,
    field: Field,
    value: String,
    number: Option<serde_json::Number>,
    checked: Option<bool>,
}

impl Input {
    fn integer(&self) -> Option<i64> {
        self.number
            .as_ref()?
            .as_i64()
            .filter(|n| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(n))
    }

    fn invalid(&self, sequence: &Value) -> Option<Value> {
        let movement = &sequence["movement_after"][self.index];
        let n = self.number.as_ref().and_then(serde_json::Number::as_f64);
        let (previous, message) = match self.field {
            Field::Wait if self.integer().is_none_or(|n| n < 0) => (
                &sequence["wait_after_ticks"][self.index],
                "待機時間は0以上の整数で入力してください。".to_owned(),
            ),
            Field::Speed if !n.is_some_and(|n| 0.0 < n && n <= motion::MAX_SPEED) => (
                &movement["speed_px_per_tick"],
                format!(
                    "移動速度は0より大きく{}以下で入力してください。",
                    motion::MAX_SPEED
                ),
            ),
            Field::TargetX | Field::TargetY
                if !n.is_some_and(|n| n.abs() <= motion::MAX_TARGET) =>
            {
                (
                    &movement["target"][usize::from(matches!(self.field, Field::TargetY))],
                    format!(
                        "移動先座標は±{}以内で入力してください。",
                        motion::MAX_TARGET
                    ),
                )
            }
            _ => return None,
        };
        Some(json!({"invalid":message,"previous":previous}))
    }

    fn apply(self, sequence: &mut Value, markers: &mut Value) -> Result<()> {
        use Field::*;
        let i = self.index;
        match self.field {
            Motion => sequence["stages"][i] = Value::String(self.value),
            Wait => sequence["wait_after_ticks"][i] = json!(self.integer()),
            Move => {
                sequence["movement_after"][i] = if self.checked == Some(true) {
                    json!({"target":[0,0],"speed_px_per_tick":4,"start_on":"motion_end"})
                } else {
                    Value::Null
                }
            }
            TargetX | TargetY | Speed | StartOn => {
                let movement = &mut sequence["movement_after"][i];
                if movement.is_null() {
                    return Ok(());
                }
                obj_mut(movement)?;
                match self.field {
                    TargetX | TargetY => {
                        let axis = usize::from(matches!(self.field, TargetY));
                        *arr_mut(&mut movement["target"])?
                            .get_mut(axis)
                            .ok_or("移動先不正")? = json!(self.number);
                    }
                    Speed => movement["speed_px_per_tick"] = json!(self.number),
                    _ => movement["start_on"] = Value::String(self.value),
                }
            }
            _ => self.marker(arr_mut(markers)?.get_mut(i).ok_or("Marker位置不正")?)?,
        }
        Ok(())
    }
    fn marker(self, m: &mut Value) -> Result<()> {
        use Field::*;
        obj_mut(m)?;
        match self.field {
            Type => {
                m["type"] = json!(self.value);
                m["track"] = json!(self.value);
                let (key, default) = match self.value.as_str() {
                    "reaction_motion" => ("motion", "damage"),
                    "voice_request" | "se_request" => ("voice_identifier", ""),
                    _ => return Ok(()),
                };
                let settings = obj_mut(&mut m["settings"])?;
                if settings
                    .get(key)
                    .is_none_or(|v| v.is_null() || v == "" || v == false || v.as_f64() == Some(0.))
                {
                    settings.insert(key.into(), json!(default));
                }
            }
            Label => m["label"] = Value::String(self.value),
            Role => m["target_role"] = Value::String(self.value),
            StageId | Anchor | Offset => {
                let when = obj_mut(&mut m["when"])?;
                let (key, value) = match self.field {
                    StageId => ("stage_id", Value::String(self.value)),
                    Anchor => ("anchor", Value::String(self.value)),
                    _ => ("offset_ticks", json!(self.integer().unwrap_or_default())),
                };
                when.insert(key.into(), value);
            }
            Identifier => {
                let key = if m["type"] == "reaction_motion" {
                    "motion"
                } else {
                    "voice_identifier"
                };
                obj_mut(&mut m["settings"])?.insert(key.into(), Value::String(self.value));
            }
            _ => return Err("Marker項目不正".into()),
        }
        Ok(())
    }
}

pub(crate) fn preview_change(sequence: &Value, markers: &Value, change: Input) -> Result<Value> {
    if let Some(error) = change.invalid(sequence) {
        return Ok(error);
    }
    let mut sequence = sequence.clone();
    let mut markers = markers.clone();
    let count = check_stage_arrays(&mut sequence)?;
    if change.index >= count
        && matches!(
            change.field,
            Field::Motion
                | Field::Wait
                | Field::Move
                | Field::Speed
                | Field::TargetX
                | Field::TargetY
                | Field::StartOn
        )
    {
        return Err("Motion位置不正".into());
    }
    change.apply(&mut sequence, &mut markers)?;
    finish_preview(sequence, markers)
}
