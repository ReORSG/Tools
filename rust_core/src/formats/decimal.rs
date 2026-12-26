//! Bounded exact decimal lexemes for Quest numeric validation and serialization.
use crate::Result;
use serde_json::{Number, Value};
const MAX_DIGITS: usize = 5 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    negative: bool,
    digits: String,
    exponent: i64,
}
impl Decimal {
    pub fn parse(s: &str) -> Result<Self> {
        let (negative, s) = if let Some(s) = s.strip_prefix('-') {
            (true, s)
        } else {
            (false, s.strip_prefix('+').unwrap_or(s))
        };
        let (mantissa, exponent) = match s.split_once(['e', 'E']) {
            Some((m, x)) => (m, x.parse::<i64>().map_err(|_| "指数不正")?),
            None => (s, 0),
        };
        let (a, b) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if a.len() + b.len() == 0
            || a.len() + b.len() > MAX_DIGITS
            || !a.bytes().chain(b.bytes()).all(|b| b.is_ascii_digit())
        {
            return Err("十進数不正".into());
        }
        let mut digits = format!("{a}{b}");
        let mut exp = exponent.checked_sub(b.len() as i64).ok_or("指数範囲外")?;
        let leading = digits.bytes().take_while(|b| *b == b'0').count();
        digits.drain(..leading);
        if digits.is_empty() {
            return Ok(Self {
                negative: false,
                digits: "0".into(),
                exponent: 0,
            });
        }
        let trailing = digits.bytes().rev().take_while(|b| *b == b'0').count();
        digits.truncate(digits.len() - trailing);
        exp = exp.checked_add(trailing as i64).ok_or("指数範囲外")?;
        Ok(Self {
            negative,
            digits,
            exponent: exp,
        })
    }
    pub fn from_value(v: &Value) -> Result<Self> {
        Self::parse(&v.as_number().ok_or("JSON数値が必要")?.to_string())
    }
    pub fn is_zero(&self) -> bool {
        self.digits == "0"
    }
    pub fn is_negative(&self) -> bool {
        self.negative
    }
    pub fn shift(mut self, power: i64) -> Result<Self> {
        if !self.is_zero() {
            self.exponent = self.exponent.checked_add(power).ok_or("指数範囲外")?;
        }
        Ok(self)
    }
    pub fn at_most_one(&self) -> bool {
        !self.negative
            && (self.is_zero()
                || self.exponent as i128 + self.digits.len() as i128 <= 0
                || self.digits == "1" && self.exponent == 0)
    }
    pub fn plain(&self) -> Result<String> {
        let mut out = String::new();
        self.append_plain(&mut out)?;
        Ok(out)
    }

    fn append_plain(&self, out: &mut String) -> Result<()> {
        if self.is_zero() {
            out.push('0');
            return Ok(());
        }
        let pos = self.digits.len() as i128 + self.exponent as i128;
        let max = 4096_i128;
        if pos > max || pos < -max || self.digits.len() as i128 + (-pos).max(0) > max {
            return Err("十進展開サイズ上限超過".into());
        }
        if self.negative {
            out.push('-');
        }
        if pos <= 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-pos) as usize));
            out.push_str(&self.digits);
        } else if pos >= self.digits.len() as i128 {
            out.push_str(&self.digits);
            out.extend(std::iter::repeat_n('0', pos as usize - self.digits.len()));
        } else {
            let p = pos as usize;
            out.push_str(&self.digits[..p]);
            out.push('.');
            out.push_str(&self.digits[p..]);
        }
        Ok(())
    }
    pub fn number(&self) -> Result<Number> {
        self.plain()?.parse::<Number>().map_err(|e| e.to_string())
    }
    pub fn probability(&self) -> Result<f64> {
        if !self.at_most_one() {
            return Err("重みは0～1です".into());
        }
        // Exponent form avoids expansion for very small values.
        let s = format!("{}e{}", self.digits, self.exponent);
        let n = s.parse::<f64>().map_err(|_| "重み不正")?;
        if !n.is_finite() || !self.is_zero() && (n as f32) == 0.0 {
            return Err("重みを正の有限f32で表現できません".into());
        }
        Ok(n)
    }
}
pub fn emit(v: &Value) -> Result<String> {
    let mut output = String::new();
    append_json(&mut output, v)?;
    Ok(output)
}

pub(crate) fn append_json(output: &mut String, v: &Value) -> Result<()> {
    match v {
        Value::Number(_) => return Decimal::from_value(v)?.append_plain(output),
        Value::Array(a) => {
            output.push('[');
            for (index, value) in a.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                append_json(output, value)?;
            }
            output.push(']');
        }
        Value::Object(o) => {
            output.push('{');
            for (index, (key, value)) in o.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                output.push_str(&serde_json::to_string(key).map_err(|e| e.to_string())?);
                output.push(':');
                append_json(output, value)?;
            }
            output.push('}');
        }
        _ => output.push_str(&serde_json::to_string(v).map_err(|e| e.to_string())?),
    }
    Ok(())
}
