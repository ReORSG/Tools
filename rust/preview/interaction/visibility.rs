use std::cell::RefCell;

thread_local! {
    static DRAW_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static OPEN: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    static MEMBERSHIP: RefCell<Vec<Option<usize>>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_run() -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Some(result) = scene_logic::document::draft_visibility(bytes) else {
            return 0;
        };
        DRAW_ORDER.with_borrow_mut(|order| {
            order.clear();
            order.extend(
                result
                    .visible
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, visible)| visible.then_some(index)),
            );
        });
        OPEN.replace(result.open);
        MEMBERSHIP.replace(result.membership);
        1
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn reach_draw_count() -> usize {
    DRAW_ORDER.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_draw_at(index: usize) -> usize {
    DRAW_ORDER.with_borrow(|order| order[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_open(index: usize) -> u32 {
    OPEN.with_borrow(|open| u32::from(open[index]))
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_group(index: usize) -> i32 {
    MEMBERSHIP.with_borrow(|membership| {
        membership
            .get(index)
            .copied()
            .flatten()
            .and_then(|group| i32::try_from(group).ok())
            .unwrap_or(-1)
    })
}
