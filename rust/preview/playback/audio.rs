use scene_logic::audio::{BgmCommand, EffectCommand, OwnedAudio, OwnedTrack, Token, Volume};
use scene_logic::document::resolve_attached_effect;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[unsafe(no_mangle)]
pub extern "C" fn preview_attached_effect() -> i32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok((entry, names)) = serde_json::from_slice::<(Value, Vec<String>)>(bytes) else {
            return -2;
        };
        match resolve_attached_effect(&entry, |name| names.iter().position(|value| value == name)) {
            Ok(Some(index)) => i32::try_from(index).unwrap_or(-2),
            Ok(None) => -1,
            Err(_) => -2,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_bgm_select() -> i32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok((names, requested)) = serde_json::from_slice::<(Vec<String>, Option<String>)>(bytes)
        else {
            return -2;
        };
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        match crate::audio_policy::selection_index(&names, requested.as_deref()) {
            Ok(Some(index)) => i32::try_from(index).unwrap_or(-2),
            Ok(None) => -1,
            Err(_) => -2,
        }
    })
}

#[derive(Default)]
struct EffectSlots {
    serial: u32,
    playback: OwnedAudio,
    reserved: BTreeMap<u32, Token>,
}

thread_local! {
    static EFFECTS: RefCell<EffectSlots> = RefCell::new(EffectSlots::default());
    static MUSIC: RefCell<(OwnedAudio, Option<Token>)> = RefCell::new((OwnedAudio::default(), None));
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare_preview_bgm(reset_playing: u32) -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok(hash) = std::str::from_utf8(bytes) else {
            return 0;
        };
        let Some(content_id) = crate::audio_policy::bgm_content_id(hash) else {
            return 0;
        };
        MUSIC.with_borrow_mut(|(audio, pending)| {
            if reset_playing != 0 {
                *pending = None;
                audio.silence();
            }
            let track = OwnedTrack {
                content_id,
                looped: true,
                volume: Volume::percent(100).expect("valid volume"),
            };
            let Ok(token) = audio.prepare_bgm(track) else {
                return 0;
            };
            *pending = Some(token);
            u32::try_from(token.sequence()).unwrap_or(0)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn retain_preview_bgm(sequence: u32) -> u32 {
    u32::from(matches!(
        preview_bgm_permission(sequence),
        Some(BgmCommand::Keep)
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn await_preview_bgm_permission(sequence: u32) -> u32 {
    u32::from(matches!(
        preview_bgm_permission(sequence),
        Some(BgmCommand::AwaitPermission)
    ))
}

fn preview_bgm_permission(sequence: u32) -> Option<BgmCommand<String>> {
    MUSIC.with_borrow_mut(|(audio, pending)| {
        let token = pending.filter(|token| token.sequence() == u64::from(sequence))?;
        let command = audio.finish_bgm(token, false).ok()?;
        if matches!(command, BgmCommand::Keep) {
            *pending = None;
        }
        Some(command)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn finish_preview_bgm(sequence: u32) -> u32 {
    MUSIC.with_borrow_mut(|(audio, pending)| {
        let Some(token) = pending.filter(|token| token.sequence() == u64::from(sequence)) else {
            return 0;
        };
        *pending = None;
        match audio.finish_bgm(token, true) {
            Ok(BgmCommand::Keep) => 1,
            Ok(BgmCommand::Start(_)) => 2,
            _ => 0,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn cancel_preview_bgm(sequence: u32) {
    MUSIC.with_borrow_mut(|(audio, pending)| {
        if let Some(token) = pending.filter(|token| token.sequence() == u64::from(sequence))
            && audio.cancel_bgm(token)
        {
            *pending = None;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn stop_preview_bgm() {
    MUSIC.with_borrow_mut(|(audio, pending)| {
        *pending = None;
        audio.silence();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reserve_effect() -> u32 {
    crate::preview::input_buffer::with_input(|bytes| {
        let Ok(name) = std::str::from_utf8(bytes) else {
            return 0;
        };
        if name.is_empty() {
            return 0;
        }
        reserve_named_effect(name)
    })
}

fn reserve_named_effect(name: &str) -> u32 {
    EFFECTS.with_borrow_mut(|effects| {
        let Some(serial) = effects.serial.checked_add(1) else {
            return 0;
        };
        effects.serial = serial;
        if effects.reserved.is_empty() {
            // Independent manual preview requests have no scene activation to deduplicate.
            // Release their history when no pending or playing effect can still complete.
            effects.playback = OwnedAudio::default();
        }
        let generation = effects.playback.generation();
        let Ok(EffectCommand::Load { token, .. }) =
            effects
                .playback
                .reserve_effect(generation, u64::from(serial), name.to_owned())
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
            Ok(EffectCommand::Play { .. })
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
        effects.playback = OwnedAudio::default();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_gain(percent: u32) -> f64 {
    Volume::percent(percent.min(100) as u8)
        .expect("bounded volume")
        .gain()
}
