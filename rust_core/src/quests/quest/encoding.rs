use super::contract::{MAX_BYTES, STATUS_FIELDS, parse};
use super::validation::validate;
use super::waves::sorted_waves;
use crate::Result;
use serde_json::Value;

/// Validated compact export with numeric key order and stable field ordering.
/// Decimal values are emitted without binary floating-point conversion.
pub fn serialize(doc: &Value) -> Result<String> {
    let errors = validate(doc);
    if let Some(first) = errors.first() {
        return Err(format!(
            "書出し不可: {}（ほか{}件）",
            first.message,
            errors.len() - 1
        ));
    }
    let mut output = String::new();
    object(&mut output, |root| {
        root.value("ap_cost", &doc["ap_cost"])?;
        if let Some(value) = doc.get("clear_exp") {
            root.value("difficulty", &Value::from(super::difficulty(doc)?))?;
            root.value("clear_exp", value)?;
        }
        root.value("clear_rewards", &doc["clear_rewards"])?;
        root.field("enemy_status", |output| {
            object(output, |statuses| {
                for (key, value) in numeric(&doc["enemy_status"])? {
                    statuses.field(key, |output| {
                        object(output, |status| {
                            for field in STATUS_FIELDS {
                                status.value(field, &value[field])?;
                            }
                            Ok(())
                        })
                    })?;
                }
                Ok(())
            })
        })?;
        for wave in sorted_waves(doc) {
            root.field(&wave, |output| {
                object(output, |wave_object| {
                    wave_object.field("placement", |output| {
                        placement(output, &doc[&wave]["placement"])
                    })
                })
            })?;
        }
        Ok(())
    })?;
    if output.len() > MAX_BYTES {
        return Err("Quest保存サイズ上限超過".into());
    }
    if !validate(&parse(output.as_bytes())?).is_empty() {
        return Err("Quest出力の再検証に失敗".into());
    }
    Ok(output)
}

struct Object<'a> {
    output: &'a mut String,
    first: bool,
}

impl Object<'_> {
    fn field(&mut self, key: &str, write: impl FnOnce(&mut String) -> Result<()>) -> Result<()> {
        if !self.first {
            self.output.push(',');
        }
        self.first = false;
        self.output
            .push_str(&serde_json::to_string(key).map_err(|error| error.to_string())?);
        self.output.push(':');
        write(self.output)
    }

    fn value(&mut self, key: &str, value: &Value) -> Result<()> {
        self.field(key, |output| crate::decimal::append_json(output, value))
    }
}

fn object(output: &mut String, write: impl FnOnce(&mut Object<'_>) -> Result<()>) -> Result<()> {
    output.push('{');
    write(&mut Object {
        output,
        first: true,
    })?;
    output.push('}');
    Ok(())
}

fn numeric(value: &Value) -> Result<Vec<(&String, &Value)>> {
    let mut rows = value
        .as_object()
        .ok_or("辞書形式不正")?
        .iter()
        .collect::<Vec<_>>();
    rows.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    Ok(rows)
}

fn enemy(output: &mut String, value: &Value, fixed: bool) -> Result<()> {
    object(output, |fields| {
        fields.value("id", &value["id"])?;
        if fixed {
            let mut multi = value["multi"].as_array().ok_or("multi形式不正")?.clone();
            multi.sort_by_key(Value::as_u64);
            fields.value("multi", &Value::Array(multi))?;
        }
        fields.field("drop", |output| {
            object(output, |drops| {
                for (key, drop) in numeric(&value["drop"])? {
                    drops.field(key, |output| {
                        object(output, |fields| {
                            fields.value("probability", &drop["probability"])?;
                            fields.value("count", &drop["count"])
                        })
                    })?;
                }
                Ok(())
            })
        })?;
        fields.value("bosstype", &value["bosstype"])
    })
}

fn placement(output: &mut String, value: &Value) -> Result<()> {
    object(output, |fields| {
        fields.value("mode", &value["mode"])?;
        if value["mode"] == "fixed" {
            return fields.field("slots", |output| {
                object(output, |slots| {
                    for (key, value) in numeric(&value["slots"])? {
                        slots.field(key, |output| enemy(output, value, true))?;
                    }
                    Ok(())
                })
            });
        }
        fields.value("min_count", &value["min_count"])?;
        fields.value("max_count", &value["max_count"])?;
        fields.field("candidates", |output| {
            let candidates = value["candidates"].as_array().ok_or("候補形式不正")?;
            output.push('[');
            for (index, value) in candidates.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                enemy(output, value, false)?;
            }
            output.push(']');
            Ok(())
        })
    })
}
