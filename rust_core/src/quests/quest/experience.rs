use super::waves::{enemies, sorted_waves};
use crate::{decimal::Decimal, Result};
use serde_json::Value;

pub fn difficulty(doc: &Value) -> Result<u64> {
    let waves = sorted_waves(doc);
    if waves.is_empty() {
        return Err("難易度の計算にはWaveが必要です。".into());
    }
    let mut totals = [0_u128; 3];
    for wave in waves {
        let entries = enemies(&doc[&wave]);
        if entries.is_empty() {
            return Err(format!("{wave}: 敵が配置されていません。"));
        }
        for (total, field) in totals.iter_mut().zip(["hp", "attack", "defense"]) {
            let values = entries.iter().map(|(_, entry)| {
                let id = entry["id"].as_u64().ok_or("敵IDが不正です。")?;
                Decimal::from_value(&doc["enemy_status"][id.to_string()][field])?.plain()
            });
            *total = total
                .checked_add(floor_mean(values, entries.len() as u128)?)
                .ok_or("能力値の合計が計算範囲を超えています。")?;
        }
    }

    // difficulty = floor((HP stage + attack stage + defense stage) / 3).
    Ok((stage(totals[0], true) + stage(totals[1], false) + stage(totals[2], false)) / 3)
}

pub fn automatic_clear_exp(doc: &Value) -> Result<u128> {
    let ap = doc["ap_cost"].as_u64().ok_or("消費APが不正です。")?;
    // Clear EXP = nominal AP cost × difficulty.
    Ok(u128::from(ap) * u128::from(difficulty(doc)?))
}

fn floor_mean(values: impl Iterator<Item = Result<String>>, count: u128) -> Result<u128> {
    let mut quotient = 0_u128;
    let mut remainder = 0_u128;
    let mut columns = Vec::new();
    for value in values {
        let value = value?;
        let (whole, fraction) = value.split_once('.').unwrap_or((&value, ""));
        let whole = whole
            .parse::<u128>()
            .map_err(|_| "能力値が計算範囲外です。")?;
        quotient += whole / count;
        remainder += whole % count;
        if columns.len() < fraction.len() {
            columns.resize(fraction.len(), 0_u128);
        }
        for (column, digit) in columns.iter_mut().zip(fraction.bytes()) {
            *column += u128::from(digit - b'0');
        }
    }
    // floor(sum / count) = sum(whole / count) + (sum(whole % count) + fractional carry) / count.
    let carry = columns
        .into_iter()
        .rev()
        .fold(0, |carry, column| (carry + column) / 10);
    Ok(quotient + (remainder + carry) / count)
}

fn stage(total: u128, hp: bool) -> u64 {
    for n in (2..=33).rev() {
        if total >= arena_lower(n, hp) {
            if n == 33 {
                let (factor, base) = if hp { (500, 5_001) } else { (175, 1_751) };
                // Invert total >= factor × (n - 1)^2 + base.
                return (((total - base) / factor).isqrt() + 1) as u64;
            }
            return n as u64;
        }
    }
    1
}

fn arena_lower(n: u128, hp: bool) -> u128 {
    // Arena band formulas apply directly to the stage. Other bands use the guild upper bound + 1.
    match (hp, n) {
        (true, 5..=19) => 4_100 * n + 1_350,
        (true, 20..=23) => 79_250 + 13_000 * (n - 19),
        (false, 4..=5) => 1_500 * n + 1_000,
        (false, 6..=19) => 1_500 * n,
        (false, 20..=21) => 28_500 + 3_400 * (n - 19),
        (false, 22..=24) => 39_500 + 7_000 * (n - 22),
        (true, _) => 500 * (n - 1).pow(2) + 5_001,
        (false, _) => 175 * (n - 1).pow(2) + 1_751,
    }
}
