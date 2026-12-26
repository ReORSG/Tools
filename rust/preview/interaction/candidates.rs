use crate::preview::input_buffer::with_input;
use crate::scene_files::{SceneCandidates, valid_filename};
use std::cell::RefCell;

thread_local! {
    static PENDING: RefCell<SceneCandidates> = RefCell::default();
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scene_filename_valid() -> bool {
    with_input(|bytes| std::str::from_utf8(bytes).is_ok_and(valid_filename))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scene_candidates_append() -> bool {
    with_input(|bytes| {
        let Ok(paths) = serde_json::from_slice::<Vec<String>>(bytes) else {
            return false;
        };
        PENDING.with_borrow_mut(|items| {
            for path in paths {
                items.add(&path);
            }
        });
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scene_candidates_finish(cancel: bool) -> usize {
    let items = PENDING.take();
    OUTPUT.with_borrow_mut(|output| {
        output.clear();
        if cancel || serde_json::to_writer(&mut *output, &items.finish()).is_err() {
            return 0;
        }
        output.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_scene_candidates_bytes() -> *const u8 {
    OUTPUT.with_borrow(|output| output.as_ptr())
}
