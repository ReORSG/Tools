use scene_logic::document::{TransitionBinding, TransitionBindingError};
use scene_logic::transition::{Controller, Identity, RouteError, SceneName};
use serde_json::Value;
use std::cell::{Cell, RefCell};

thread_local! {
    static DESTINATION: RefCell<String> = const { RefCell::new(String::new()) };
    static ISSUE_ROW: Cell<i32> = const { Cell::new(0) };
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
    crate::preview::input_buffer::with_input(|bytes| preview_scene_name(bytes).is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_begin() -> u64 {
    crate::preview::input_buffer::with_input(|bytes| {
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
pub extern "C" fn preview_route_reset() {
    NAVIGATION.with_borrow_mut(Controller::clear_history);
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_begin_from_editor(back: bool) -> u64 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Some((origin, destination)) = preview_json(bytes)
            .and_then(|value| serde_json::from_value::<(Option<String>, String)>(value).ok())
        else {
            return 0;
        };
        NAVIGATION.with_borrow_mut(|controller| {
            controller.clear_history();
            let Some(origin) = origin.as_deref().and_then(SceneName::new) else {
                return 0;
            };
            let Ok(ticket) = controller.begin(origin, PREVIEW_IDENTITY) else {
                return 0;
            };
            if controller
                .commit(&ticket, PREVIEW_IDENTITY, origin, true)
                .is_err()
            {
                return 0;
            }
            if back {
                return controller
                    .begin_back(PREVIEW_IDENTITY)
                    .ok()
                    .flatten()
                    .map_or(0, |ticket| ticket.request());
            }
            SceneName::new(&destination)
                .and_then(|scene| controller.begin(scene, PREVIEW_IDENTITY).ok())
                .map_or(0, |ticket| ticket.request())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_route_begin_back() -> u64 {
    NAVIGATION.with_borrow_mut(|controller| {
        if let Some(previous) = controller.pending().cloned() {
            controller.fail(&previous);
        }
        controller
            .begin_back(PREVIEW_IDENTITY)
            .ok()
            .flatten()
            .map_or(0, |ticket| ticket.request())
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
    crate::preview::input_buffer::with_input(|bytes| {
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
pub extern "C" fn preview_route_cancel_request(request: u64) {
    NAVIGATION.with_borrow_mut(|controller| {
        if let Some(ticket) = controller
            .pending()
            .filter(|ticket| ticket.request() == request)
            .cloned()
        {
            controller.fail(&ticket);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_resolve() -> i32 {
    DESTINATION.with_borrow_mut(String::clear);
    crate::preview::input_buffer::with_input(|bytes| {
        let Some((value, condition)) = preview_json(bytes)
            .and_then(|value| serde_json::from_value::<(Value, Option<String>)>(value).ok())
        else {
            return -1;
        };
        let binding = match TransitionBinding::parse(&value) {
            Ok(binding) => binding,
            Err(error) => return -validation_code(error),
        };
        if binding.as_transition().is_back() {
            return NAVIGATION.with_borrow(|controller| {
                controller.history().back_destination().map_or(0, |scene| {
                    DESTINATION.with_borrow_mut(|destination| {
                        destination.push_str(scene.as_str());
                        i32::try_from(destination.len()).unwrap_or(-1)
                    })
                })
            });
        }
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
pub extern "C" fn preview_transition_validate() -> u32 {
    validate_transition(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_transition_validate() -> u32 {
    validate_transition(true)
}

fn validate_transition(check_filenames: bool) -> u32 {
    ISSUE_ROW.set(0);
    crate::preview::input_buffer::with_input(|bytes| {
        let Some(value) = preview_json(bytes) else {
            return 1;
        };
        match TransitionBinding::parse(&value) {
            Ok(_) => {
                if check_filenames
                    && let Some(row) = crate::scene_files::reserved_destination(&value)
                {
                    ISSUE_ROW.set(row);
                    return validation_code(TransitionBindingError::Scene) as u32;
                }
                0
            }
            Err(error) => {
                ISSUE_ROW.set(validation_row(&value, &error));
                validation_code(error) as u32
            }
        }
    })
}

/// One-based row for a conditional issue, negative for a duplicate condition.
#[unsafe(no_mangle)]
pub extern "C" fn preview_transition_issue_row() -> i32 {
    ISSUE_ROW.get()
}

fn validation_row(value: &Value, error: &TransitionBindingError<'_>) -> i32 {
    let Some(routes) = value["routes"].as_array() else {
        return 0;
    };
    let index = match error {
        TransitionBindingError::Scene => routes
            .iter()
            .position(|route| route["scene"].as_str().and_then(SceneName::new).is_none()),
        TransitionBindingError::Condition => routes
            .iter()
            .position(|route| !route["condition"].is_string()),
        TransitionBindingError::Routes(RouteError::InvalidCondition(name)) => {
            routes.iter().position(|route| route["condition"] == *name)
        }
        TransitionBindingError::Routes(RouteError::DuplicateCondition(name)) => {
            let duplicate = routes
                .iter()
                .enumerate()
                .filter(|(_, route)| route["condition"] == *name)
                .nth(1);
            return duplicate.map_or(0, |(index, _)| -i32::try_from(index + 1).unwrap_or(0));
        }
        _ => None,
    };
    index.map_or(0, |index| i32::try_from(index + 1).unwrap_or(0))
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
