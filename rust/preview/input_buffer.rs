use std::cell::RefCell;
thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}
pub(super) fn with_input<T>(read: impl FnOnce(&[u8]) -> T) -> T {
    INPUT.with_borrow(|buffer| read(buffer))
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_buffer(length: usize) -> *mut u8 {
    if length > scene_logic::json::MAX_JSON_BYTES {
        return std::ptr::null_mut();
    }
    INPUT.with_borrow_mut(|buffer| {
        buffer.resize(length, 0);
        buffer.as_mut_ptr()
    })
}
