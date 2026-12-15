use scene_logic::input::{Context, Hit, HitSelection, Input, Target};
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Input<()>> = RefCell::new(Input::default());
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
    kind: u32,
) -> u32 {
    INPUT.with_borrow_mut(|input| {
        if !input.available(busy != 0, button) {
            return 0;
        }
        let target = match kind {
            1 => Some(Target::Button(())),
            2 => Some(Target::Toggle(())),
            3 => None,
            _ => return 0,
        };
        let hit = target.map(|target| Hit {
            target,
            enabled: true,
        });
        u32::from(
            input
                .press(
                    context(revision),
                    pointer,
                    hit.as_slice(),
                    (kind == 3).then_some(()),
                    HitSelection::Frontmost,
                )
                .is_some(),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_move(pointer: i32, revision: u32, inside: u32) -> u32 {
    INPUT.with_borrow_mut(|input| {
        u32::from(
            input
                .move_pointer(pointer, context(revision), inside != 0)
                .is_some(),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_release(
    pointer: i32,
    revision: u32,
    busy: u32,
    inside: u32,
) -> u32 {
    INPUT.with_borrow_mut(|input| {
        u32::from(
            input
                .release(pointer, context(revision), busy != 0, inside != 0)
                .is_some_and(|release| release.activate),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_cancel() {
    INPUT.with_borrow_mut(Input::cancel);
}
