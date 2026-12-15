use scene_logic::edit::{AssetRef, Kind};
use scene_logic::input::{Context, Hit, HitSelection, Input, Target};
use std::cell::RefCell;

#[derive(Default)]
struct PreviewInput {
    input: Input<()>,
    reference: String,
}

thread_local! {
    static INPUT: RefCell<PreviewInput> = RefCell::new(PreviewInput::default());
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
    with_reference(|reference| {
        INPUT.with_borrow_mut(|state| {
            if !state.input.available(busy != 0, button) || (kind == 3) != reference.is_empty() {
                return 0;
            }
            let reference_kind = AssetRef::parse(reference).map(|asset| asset.parts().0);
            let target = match (kind, reference_kind) {
                (1, Some(Kind::Button)) => Some(Target::Button(())),
                (2, Some(Kind::Toggle)) => Some(Target::Toggle(())),
                (3, None) => None,
                _ => return 0,
            };
            let hit = target.map(|target| Hit {
                target,
                enabled: true,
            });
            let accepted = state
                .input
                .press(
                    context(revision),
                    pointer,
                    hit.as_slice(),
                    (kind == 3).then_some(()),
                    HitSelection::Frontmost,
                )
                .is_some();
            if accepted {
                state.reference.clear();
                state.reference.push_str(reference);
            }
            u32::from(accepted)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_move(pointer: i32, revision: u32) -> u32 {
    with_reference(|reference| {
        INPUT.with_borrow_mut(|state| {
            let cancelled = state
                .input
                .move_pointer(pointer, context(revision), state.reference == reference)
                .is_some();
            if cancelled {
                state.reference.clear();
            }
            u32::from(cancelled)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_release(pointer: i32, revision: u32, busy: u32) -> u32 {
    with_reference(|reference| {
        INPUT.with_borrow_mut(|state| {
            let release = state.input.release(
                pointer,
                context(revision),
                busy != 0,
                state.reference == reference,
            );
            if release.is_some() {
                state.reference.clear();
            }
            u32::from(release.is_some_and(|release| release.activate))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_input_cancel() {
    INPUT.with_borrow_mut(|state| {
        state.input.cancel();
        state.reference.clear();
    });
}

fn with_reference(action: impl FnOnce(&str) -> u32) -> u32 {
    super::preview_layout::with_input(|bytes| std::str::from_utf8(bytes).map_or(0, action))
}
