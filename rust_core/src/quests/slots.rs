//! Browser slot controls also display partially edited, conflicting placements.
use serde_json::{json, Value};
use std::collections::BTreeSet;

const BOARD: std::ops::RangeInclusive<u8> = 1..=9;

pub(crate) fn rows(
    selected: Option<f64>,
    multi: &[Value],
    others: &[(Option<f64>, Vec<Value>)],
) -> Value {
    let mut rows = Vec::with_capacity(BOARD.len());
    for slot in BOARD {
        let number = Some(f64::from(slot));
        let checked = multi.iter().any(|n| n.as_f64() == number);
        let occupied = others.iter().any(|(owner, additional)| {
            *owner == number || additional.iter().any(|n| n.as_f64() == number)
        });
        rows.push(json!({"slot":slot,"checked":checked,"occupied":occupied,"disabled":occupied||number==selected}));
    }
    Value::Array(rows)
}

pub(crate) fn toggle(mut slots: BTreeSet<i64>, slot: i64, checked: bool) -> BTreeSet<i64> {
    if checked {
        slots.insert(slot);
    } else {
        slots.remove(&slot);
    }
    slots
}
