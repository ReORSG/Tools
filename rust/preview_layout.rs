use serde_json::Value;
use std::cell::RefCell;

thread_local! {
    static LAYER_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CHILDREN: RefCell<Vec<[usize; 2]>> = const { RefCell::new(Vec::new()) };
    static ROOT_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn with_input<T>(read: impl FnOnce(&[u8]) -> T) -> T {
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

#[unsafe(no_mangle)]
pub extern "C" fn preview_roots_read() -> i32 {
    INPUT.with_borrow(|buffer| {
        let Ok((references, order)) = serde_json::from_slice::<(Vec<String>, Vec<Value>)>(buffer)
        else {
            return -1;
        };
        ROOT_ORDER.replace(scene_logic::document::draft_root_order(&references, &order));
        i32::try_from(references.len()).unwrap_or(-1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_root_at(index: usize) -> usize {
    ROOT_ORDER.with_borrow(|order| order[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_events_read() -> i32 {
    INPUT.with_borrow(|buffer| {
        let Ok(roots) = serde_json::from_slice::<Vec<Value>>(buffer) else {
            return -1;
        };
        let children = scene_logic::document::draft_show_links(&roots);
        let count = i32::try_from(children.len()).unwrap_or(-1);
        CHILDREN.set(children);
        count
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_event_child(index: usize, field: usize) -> usize {
    CHILDREN.with_borrow(|children| children[index][field])
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_named_layout_run() -> i32 {
    with_input(|input| {
        let Ok(rows) = serde_json::from_slice::<Vec<(String, Option<usize>, Option<usize>)>>(input)
        else {
            return -1;
        };
        let (valid, order) = scene_logic::document::draft_visual_order(&rows);
        LAYER_ORDER.replace(order);
        i32::from(valid)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_at(index: usize) -> usize {
    LAYER_ORDER.with_borrow(|order| order[index])
}
