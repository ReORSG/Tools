use super::normalize_effect;
use crate::Result;
use serde::{Deserialize, Serialize};

const KINDS: [&str; 5] = ["ATK", "DEF", "SPD", "SKILLRATE", "SKILLPOWER"];

const SCOPES: [&str; 3] = ["BATTLE", "CB", "BOTH"];
const CONDITIONS: [&str; 5] = ["ALL", "SLASH", "PIERCE", "STRIKE", "RANGED"];

#[derive(Clone, Serialize, Deserialize)]
pub struct EditorEffect {
    enabled: bool,
    scope: String,
    condition_id: usize,
    attack_correction: i32,
    defense_correction: i32,
    speed_correction: i32,
    skill_activation_correction: i32,
    skill_power_correction: i32,
}
impl EditorEffect {
    pub(crate) fn board_summary(&self) -> Result<serde_json::Value> {
        self.validate()?;
        let mut labels = ["攻", "防", "速", "発動", "威力"]
            .into_iter()
            .zip(self.amounts())
            .filter(|(_, amount)| *amount != 0)
            .take(2)
            .map(|(label, amount)| {
                let direction = if amount < 0 { "DOWN" } else { "UP" };
                format!("{label}{direction}{}", amount.unsigned_abs())
            });
        let summary = match (labels.next(), labels.next()) {
            (Some(first), Some(second)) => format!("{first}  {second}"),
            (Some(first), None) => first,
            _ => return Ok(serde_json::json!({"effectless": true, "label": "効果なし"})),
        };
        Ok(serde_json::json!({"effectless": false, "label": summary}))
    }

    fn amounts(&self) -> [i32; 5] {
        [
            self.attack_correction,
            self.defense_correction,
            self.speed_correction,
            self.skill_activation_correction,
            self.skill_power_correction,
        ]
    }
    pub(super) fn validate(&self) -> Result<()> {
        let amounts = self.amounts();
        if !SCOPES.contains(&self.scope.as_str())
            || self.condition_id >= CONDITIONS.len()
            || amounts.iter().any(|n| n.unsigned_abs() > 10)
        {
            return Err("Invalid formation effect values".into());
        }
        if !self.enabled
            && (self.scope != "BATTLE" || self.condition_id != 0 || amounts.iter().any(|n| *n != 0))
        {
            return Err("Disabled formation effect retains settings".into());
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<String> {
        self.validate()?;
        let segments = KINDS
            .iter()
            .zip(self.amounts())
            .filter(|(_, n)| *n != 0)
            .map(|(kind, n)| {
                format!(
                    "{kind}{}{}",
                    if n < 0 { "DOWN" } else { "UP" },
                    n.unsigned_abs()
                )
            })
            .collect::<Vec<_>>();
        if segments.is_empty() {
            return Ok("NONE".into());
        }
        Ok(format!(
            "{}_{}_{}",
            self.scope,
            CONDITIONS[self.condition_id],
            segments.join("|")
        ))
    }
}
pub(super) fn decode_editor_effect(code: &str) -> Result<EditorEffect> {
    let mut values = [0; 5];
    let (enabled, scope, condition_id) = if code == "NONE" {
        (false, "BATTLE", 0)
    } else {
        normalize_effect(code)?;
        let parts: Vec<_> = code.split('_').collect();
        let condition = CONDITIONS
            .iter()
            .position(|c| *c == parts[1])
            .ok_or("Invalid effect condition")?;
        for token in parts[2].split('|') {
            let (index, tail) = KINDS
                .iter()
                .enumerate()
                .find_map(|(i, k)| token.strip_prefix(k).map(|tail| (i, tail)))
                .ok_or("Invalid effect")?;
            let (sign, digits) = if let Some(n) = tail.strip_prefix("UP") {
                (1, n)
            } else {
                (
                    -1,
                    tail.strip_prefix("DOWN")
                        .ok_or("Invalid effect direction")?,
                )
            };
            values[index] = sign * digits.parse::<i32>().map_err(|_| "Invalid effect amount")?;
        }
        (true, parts[0], condition)
    };
    Ok(EditorEffect {
        enabled,
        scope: scope.into(),
        condition_id,
        attack_correction: values[0],
        defense_correction: values[1],
        speed_correction: values[2],
        skill_activation_correction: values[3],
        skill_power_correction: values[4],
    })
}

pub fn editor_effect_amount(raw: &str, direction: &str) -> Result<i32> {
    let amount = raw
        .trim()
        .parse::<f64>()
        .map_err(|_| "Invalid effect amount")?;
    if !(0.0..=10.0).contains(&amount) || amount.fract() != 0.0 {
        return Err("Effect amount must be between 0 and 10".into());
    }
    match direction {
        "UP" | "DOWN" => editor_redirect_amount(amount as i32, direction),
        _ => Err("Invalid effect direction".into()),
    }
}

pub(crate) fn editor_redirect_amount(amount: i32, direction: &str) -> Result<i32> {
    if amount.unsigned_abs() > 10 {
        return Err("Effect amount must be between 0 and 10".into());
    }
    let magnitude = amount.abs();
    Ok(if direction == "DOWN" {
        -magnitude
    } else {
        magnitude
    })
}
