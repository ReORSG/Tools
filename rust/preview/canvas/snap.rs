use crate::editor_snap::{self, Extent, Peer};
use scene_logic::geometry::{SCENE_HEIGHT, SCENE_WIDTH};
use std::cell::Cell;

thread_local! {
    static RESULT: Cell<[f64; 4]> = const { Cell::new([f64::NAN; 4]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_snap(
    x: f64,
    y: f64,
    step: f64,
    zoom: f64,
    align: bool,
    gap: bool,
) -> bool {
    RESULT.set([f64::NAN; 4]);
    let calculate = |extent, peers: &[Peer]| {
        let Some(result) = editor_snap::snap(
            [x, y],
            step,
            zoom,
            [SCENE_WIDTH, SCENE_HEIGHT],
            [align, gap],
            extent,
            peers,
        ) else {
            return false;
        };
        RESULT.set(result);
        true
    };
    if !align && !gap {
        return calculate(([0.0; 4], [1.0; 2]), &[]);
    }
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok((extent, peers)) = serde_json::from_slice::<(Extent, Vec<Peer>)>(bytes) else {
            return false;
        };
        calculate(extent, &peers)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_snap_value(index: usize) -> f64 {
    RESULT.get()[index]
}
