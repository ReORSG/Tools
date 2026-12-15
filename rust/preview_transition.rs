use scene_logic::document::{TransitionBinding, TransitionBindingError};
use scene_logic::transition::RouteError;
use serde_json::Value;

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
