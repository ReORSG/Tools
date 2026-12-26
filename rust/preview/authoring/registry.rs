use crate::preview::input_buffer::with_input;
use std::cell::RefCell;
use std::collections::HashSet;

#[path = "toggle_choices.rs"]
mod toggle_choices;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const {RefCell::new(Vec::new())};
}

fn store(result: Option<Vec<u8>>) -> usize {
    RESULT.with_borrow_mut(|buffer| {
        buffer.clear();
        if let Some(bytes) = result {
            *buffer = bytes;
        }
        buffer.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_registry_bytes() -> *const u8 {
    RESULT.with_borrow(|buffer| buffer.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_toggle_choices() -> usize {
    type Input = (Vec<(String, Option<String>)>, Vec<String>, Option<String>);
    let choices = with_input(|bytes| {
        let (members, excluded, specific_group) = serde_json::from_slice::<Input>(bytes).ok()?;
        let excluded: HashSet<_> = excluded.into_iter().collect();
        Some(toggle_choices::initial_choices(members.iter().filter_map(
            |(name, group)| {
                let group = group.as_deref()?;
                if specific_group
                    .as_deref()
                    .is_some_and(|filter| filter != group)
                    || excluded.contains(&format!("ui.toggle button.{name}"))
                {
                    return None;
                }
                Some((name.as_str(), group))
            },
        )))
    });
    store(choices.and_then(|value| serde_json::to_vec(&value).ok()))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_available_name() -> usize {
    const NAME_LIMIT: usize = 10_000;
    let name = with_input(|bytes| {
        let (group, existing): (String, HashSet<String>) = serde_json::from_slice(bytes).ok()?;
        let base = format!("new_{}", group.replace(' ', "_"));
        if !existing.contains(&base) {
            return Some(Some(base));
        }
        Some(
            (2..NAME_LIMIT)
                .map(|suffix| format!("{base}_{suffix}"))
                .find(|candidate| !existing.contains(candidate)),
        )
    });
    store(name.and_then(|value| serde_json::to_vec(&value).ok()))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_conversion_layers() -> usize {
    type Input = (
        String,
        String,
        String,
        String,
        Vec<(String, bool, Option<String>)>,
    );
    let result = with_input(|bytes| {
        let (key, source, name, destination, layers) =
            serde_json::from_slice::<Input>(bytes).ok()?;
        let remove_children = source == "toggle button" && destination != "toggle button";
        let prefix = format!("{key}:show:");
        let target = format!("ui.{destination}.{name}");
        let removed: HashSet<_> = layers
            .iter()
            .filter(|(key, child, _)| remove_children && *child && key.starts_with(&prefix))
            .map(|(key, _, _)| key)
            .collect();
        let conflict = layers.iter().any(|(key, _, reference)| {
            reference.as_ref() == Some(&target) && !removed.contains(key)
        });
        Some((!removed.is_empty(), conflict))
    });
    store(result.and_then(|value| serde_json::to_vec(&value).ok()))
}
