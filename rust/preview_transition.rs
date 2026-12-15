use scene_logic::document::{TransitionBinding, TransitionBindingError};
use scene_logic::transition::{RouteError, valid_condition_name};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeSet;

thread_local! {
    static DESTINATION: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_resolve() -> i32 {
    DESTINATION.with_borrow_mut(String::clear);
    super::preview_layout::with_input(|bytes| {
        let Ok((value, condition)) = serde_json::from_slice::<(Value, Option<String>)>(bytes)
        else {
            return -1;
        };
        let Ok(binding) = TransitionBinding::parse(&value) else {
            return -1;
        };
        match binding
            .as_transition()
            .resolve(|name| Some(condition.as_deref() == Some(name)))
        {
            Ok(Some(scene)) => DESTINATION.with_borrow_mut(|destination| {
                destination.push_str(scene.as_str());
                i32::try_from(destination.len()).unwrap_or(-1)
            }),
            Ok(None) => 0,
            Err(_) => -1,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_destination() -> *const u8 {
    DESTINATION.with_borrow(|destination| destination.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_conditions_validate() -> i32 {
    super::preview_layout::with_input(|bytes| {
        let Ok(conditions) = serde_json::from_slice::<Vec<String>>(bytes) else {
            return i32::MIN;
        };
        let mut seen = BTreeSet::new();
        for (index, condition) in (1..).zip(conditions) {
            if !valid_condition_name(&condition) {
                return index;
            }
            if !seen.insert(condition) {
                return -index;
            }
        }
        0
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_validate() -> u32 {
    super::preview_layout::with_input(|bytes| {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return 1;
        };
        match TransitionBinding::parse(&value) {
            Ok(_) => 0,
            Err(TransitionBindingError::Scene) => 2,
            Err(
                TransitionBindingError::Condition
                | TransitionBindingError::Routes(
                    RouteError::InvalidCondition(_) | RouteError::DuplicateCondition(_),
                ),
            ) => 3,
            Err(TransitionBindingError::Routes(RouteError::InvalidCount)) => 4,
            Err(_) => 1,
        }
    })
}
