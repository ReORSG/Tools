use scene_logic::document::{TransitionBinding, TransitionBindingError};
use scene_logic::transition::{Controller, Identity, RouteError, SceneName, valid_condition_name};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeSet;

thread_local! {
    static DESTINATION: RefCell<String> = const { RefCell::new(String::new()) };
    static NAVIGATION: RefCell<Controller> = RefCell::new(Controller::default());
}

// One WASM instance serves the preview. The host binds tickets to the open editor document.
const PREVIEW_IDENTITY: Identity<'static> = Identity {
    build: "tools-preview",
    dictionary_generation: 0,
};

fn preview_json(bytes: &[u8]) -> Option<Value> {
    scene_logic::json::parse_value(std::str::from_utf8(bytes).ok()?).ok()
}

fn preview_scene_name(bytes: &[u8]) -> Option<SceneName<'_>> {
    SceneName::new(std::str::from_utf8(bytes).ok()?)
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_scene_name_valid() -> bool {
    super::preview_layout::with_input(|bytes| preview_scene_name(bytes).is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_begin() -> u64 {
    super::preview_layout::with_input(|bytes| {
        let Some(scene) = preview_scene_name(bytes) else {
            return 0;
        };
        NAVIGATION.with_borrow_mut(|controller| {
            if let Some(previous) = controller.pending().cloned() {
                controller.fail(&previous);
            }
            controller
                .begin(scene, PREVIEW_IDENTITY)
                .map_or(0, |ticket| ticket.request())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_pending(request: u64) -> bool {
    NAVIGATION.with_borrow(|controller| {
        controller
            .pending()
            .is_some_and(|ticket| ticket.request() == request)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_commit(request: u64) -> bool {
    super::preview_layout::with_input(|bytes| {
        let Some(scene) = preview_scene_name(bytes) else {
            return false;
        };
        NAVIGATION.with_borrow_mut(|controller| {
            let Some(ticket) = controller
                .pending()
                .filter(|ticket| ticket.request() == request)
                .cloned()
            else {
                return false;
            };
            controller
                .commit(&ticket, PREVIEW_IDENTITY, scene, true)
                .is_ok()
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_cancel() {
    NAVIGATION.with_borrow_mut(|controller| {
        if let Some(ticket) = controller.pending().cloned() {
            controller.fail(&ticket);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_resolve() -> i32 {
    DESTINATION.with_borrow_mut(String::clear);
    super::preview_layout::with_input(|bytes| {
        let Some((value, condition)) = preview_json(bytes)
            .and_then(|value| serde_json::from_value::<(Value, Option<String>)>(value).ok())
        else {
            return -1;
        };
        let binding = match TransitionBinding::parse(&value) {
            Ok(binding) => binding,
            Err(error) => return -validation_code(error),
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
        let Some(conditions) =
            preview_json(bytes).and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        else {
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
        let Some(value) = preview_json(bytes) else {
            return 1;
        };
        TransitionBinding::parse(&value)
            .err()
            .map_or(0, |error| validation_code(error) as u32)
    })
}

fn validation_code(error: TransitionBindingError<'_>) -> i32 {
    match error {
        TransitionBindingError::Scene => 2,
        TransitionBindingError::Condition
        | TransitionBindingError::Routes(
            RouteError::InvalidCondition(_) | RouteError::DuplicateCondition(_),
        ) => 3,
        TransitionBindingError::Routes(RouteError::InvalidCount) => 4,
        _ => 1,
    }
}
