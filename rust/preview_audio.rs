use scene_logic::audio::{MAX_SIMULTANEOUS_EFFECTS, Volume};
use std::cell::RefCell;
use std::collections::BTreeSet;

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
