use scene_logic::audio::{Audio, EffectIntent, Token, Volume};
use std::cell::RefCell;
use std::collections::BTreeMap;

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

#[derive(Default)]
struct EffectSlots {
    serial: u32,
    playback: Audio<'static>,
    reserved: BTreeMap<u32, Token>,
}

thread_local! {
    static EFFECTS: RefCell<EffectSlots> = RefCell::new(EffectSlots::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn reserve_effect() -> u32 {
    EFFECTS.with_borrow_mut(|effects| {
        let Some(serial) = effects.serial.checked_add(1) else {
            return 0;
        };
        effects.serial = serial;
        if effects.reserved.is_empty() {
            // Independent manual preview requests have no scene activation to deduplicate.
            // Release their history when no pending or playing effect can still complete.
            effects.playback = Audio::default();
        }
        let generation = effects.playback.generation();
        // The browser owns the selected recording; each preview request is its own activation.
        let Ok(EffectIntent::Load { token, .. }) =
            effects
                .playback
                .reserve_effect(generation, u64::from(serial), "preview")
        else {
            return 0;
        };
        effects.reserved.insert(serial, token);
        serial
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn start_effect(serial: u32) -> u32 {
    EFFECTS.with_borrow_mut(|effects| {
        let Some(&token) = effects.reserved.get(&serial) else {
            return 0;
        };
        u32::from(matches!(
            effects.playback.finish_effect(token, true),
            Ok(EffectIntent::Play { .. })
        ))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn release_effect(serial: u32) {
    EFFECTS.with_borrow_mut(|effects| {
        if let Some(token) = effects.reserved.remove(&serial) {
            effects.playback.release_effect(token);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_effects() {
    // Keep the serial so a delayed completion cannot release a new reservation.
    EFFECTS.with_borrow_mut(|effects| {
        effects.reserved.clear();
        effects.playback = Audio::default();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_gain(percent: u32) -> f64 {
    Volume::percent(percent.min(100) as u8)
        .expect("bounded volume")
        .gain()
}
