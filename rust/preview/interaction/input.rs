use scene_logic::edit::{AssetRef, Kind};
use scene_logic::input::{Context, Hit, HitSelection, Input, Target};
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Input<String>> = RefCell::new(Input::default());
}

fn context(revision: u32) -> Context {
    Context {
        scene_instance: 0,
        layout_revision: u64::from(revision),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_press(
    pointer: i32,
    button: i16,
    busy: u32,
    revision: u32,
    allow_background: u32,
) -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok([key, reference]) = serde_json::from_slice::<[&str; 2]>(bytes) else {
            return 0;
        };
        INPUT.with_borrow_mut(|state| {
            if !state.available(busy != 0, button) || key.is_empty() != reference.is_empty() {
                return 0;
            }
            let target = match AssetRef::parse(reference).map(|asset| asset.parts().0) {
                Some(Kind::Button | Kind::Animation | Kind::Background) => {
                    Some(Target::Button(key.to_owned()))
                }
                Some(Kind::Toggle) => Some(Target::Toggle(key.to_owned())),
                None if key.is_empty() => None,
                _ => return 0,
            };
            let hit = target.map(|target| Hit {
                target,
                enabled: true,
            });
            let accepted = state
                .press(
                    context(revision),
                    pointer,
                    hit.as_slice(),
                    (allow_background != 0).then(String::new),
                    HitSelection::Frontmost,
                )
                .is_some();
            u32::from(accepted)
        })
    })
}

fn hit_target(state: &Input<String>, pointer: i32, key: &str) -> Option<Target<String>> {
    match state.owner_ref(pointer)?.target {
        Target::Button(_) if !key.is_empty() => Some(Target::Button(key.to_owned())),
        Target::Toggle(_) if !key.is_empty() => Some(Target::Toggle(key.to_owned())),
        Target::Background(_) if key.is_empty() => Some(Target::Background(String::new())),
        _ => None,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_move(pointer: i32, revision: u32) -> u32 {
    with_key(|key| {
        INPUT.with_borrow_mut(|state| {
            let hit = hit_target(state, pointer, key);
            u32::from(
                state
                    .move_over(pointer, context(revision), hit.as_ref())
                    .is_some(),
            )
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_release(pointer: i32, revision: u32, busy: u32) -> u32 {
    with_key(|key| {
        INPUT.with_borrow_mut(|state| {
            let hit = hit_target(state, pointer, key);
            let release = state.release_over(pointer, context(revision), busy != 0, hit.as_ref());
            u32::from(release.is_some_and(|release| release.activate))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_cancel() {
    INPUT.with_borrow_mut(|state| {
        state.cancel();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_pressed_key_len(revision: u32) -> usize {
    with_pressed_button(revision, str::len).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_pressed_key_data(revision: u32) -> *const u8 {
    // The adapter decodes these bytes before its next input-state mutation.
    with_pressed_button(revision, str::as_ptr).unwrap_or(std::ptr::null())
}

fn with_pressed_button<T>(revision: u32, read: impl FnOnce(&str) -> T) -> Option<T> {
    INPUT.with_borrow(|state| {
        let press = state.active_press()?;
        if press.context == context(revision)
            && let Target::Button(key) = &press.target
        {
            return Some(read(key));
        }
        None
    })
}

fn with_key(action: impl FnOnce(&str) -> u32) -> u32 {
    crate::preview::input_buffer::with_input(|bytes| std::str::from_utf8(bytes).map_or(0, action))
}
