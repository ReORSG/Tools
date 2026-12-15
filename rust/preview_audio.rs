use scene_logic::audio::{MAX_SIMULTANEOUS_EFFECTS, Volume};
use std::cell::RefCell;
use std::collections::BTreeSet;

#[unsafe(no_mangle)]
pub extern "C" fn preview_bgm_select() -> i32 {
    super::preview_layout::with_input(|bytes| {
        let Ok((names, requested)) = serde_json::from_slice::<(Vec<String>, Option<String>)>(bytes)
        else {
            return -2;
        };
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        match super::audio_policy::selection_index(&names, requested.as_deref()) {
            Ok(Some(index)) => i32::try_from(index).unwrap_or(-2),
            Ok(None) => -1,
            Err(_) => -2,
        }
    })
}

struct EffectSlots {
    serial: u32,
    reserved: BTreeSet<u32>,
}

thread_local! {
    static EFFECTS: RefCell<EffectSlots> = const { RefCell::new(EffectSlots {
        serial: 0,
        reserved: BTreeSet::new(),
    }) };
}

#[unsafe(no_mangle)]
pub extern "C" fn reserve_effect() -> u32 {
    EFFECTS.with_borrow_mut(|effects| {
        if effects.reserved.len() >= MAX_SIMULTANEOUS_EFFECTS {
            return 0;
        }
        let Some(serial) = effects.serial.checked_add(1) else {
            return 0;
        };
        effects.serial = serial;
        effects.reserved.insert(serial);
        serial
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn release_effect(serial: u32) {
    EFFECTS.with_borrow_mut(|effects| effects.reserved.remove(&serial));
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_effects() {
    // Keep the serial so a delayed completion cannot release a new reservation.
    EFFECTS.with_borrow_mut(|effects| effects.reserved.clear());
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_gain(percent: u32) -> f64 {
    Volume::percent(percent.min(100) as u8)
        .expect("bounded volume")
        .gain()
}
