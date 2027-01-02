use serde_json::{json, Value};
use tools_core::decimal::Decimal;

pub fn try_invoke(operation: &str, input: Value) -> tools_core::Result<Value> {
    tools_core::dispatch::invoke(&json!({"operation": operation, "input": input}))
}

#[track_caller]
pub fn invoke(operation: &str, input: Value) -> Value {
    try_invoke(operation, input).expect(operation)
}

#[track_caller]
pub fn assert_same(actual: &Value, expected: &Value, context: impl std::fmt::Display) {
    assert!(
        same(actual, expected),
        "{context}: got {actual}; expected {expected}"
    );
}

/// Compare JSON values exactly, treating equivalent decimal number spellings alike.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            matches!((Decimal::from_value(a), Decimal::from_value(b)), (Ok(a), Ok(b)) if a == b)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|b| same(v, b)))
        }
        _ => a == b,
    }
}
