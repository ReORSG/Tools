use scene_logic::asset::PathUse;
use scene_logic::button::{MAX_SIDE, pressed_transform};
use scene_logic::document::button_appearance;
use scene_logic::geometry::Affine;
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};

const IMAGE_FIELDS: [&str; 5] = ["file", "uv", "source", "repeat", "edge_layout"];

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SPLIT: Cell<[u32; 2]> = const { Cell::new([0; 2]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_button_edit() -> usize {
    RESULT.with_borrow_mut(Vec::clear);
    let response = crate::preview::input_buffer::with_input(|bytes| {
        let result = serde_json::from_slice::<Value>(bytes)
            .map_err(|error| error.to_string())
            .and_then(|request| edit_candidate(&request));
        match result {
            Ok(value) => json!({"ok":true,"value":value}),
            Err(error) => json!({"ok":false,"error":error}),
        }
    });
    let bytes = response.to_string().into_bytes();
    let length = bytes.len();
    RESULT.replace(bytes);
    length
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_button_edit_bytes() -> *const u8 {
    RESULT.with_borrow(|bytes| bytes.as_ptr())
}

fn edit_candidate(request: &Value) -> Result<Value, String> {
    let mut candidate = request["original"]
        .as_object()
        .cloned()
        .ok_or("Invalid button record")?;
    let repeated = request["repeat_enabled"]
        .as_bool()
        .ok_or("Invalid button mode")?;
    let scaled = request["scale_enabled"]
        .as_bool()
        .ok_or("Invalid press mode")?;
    let replacements = &request["replacements"];
    let layouts = &request["layouts"];
    candidate.remove("repeat_width");
    candidate.remove("press_scale");
    if repeated {
        let width =
            button_width(&request["width"]).ok_or("基本幅は1〜8192の整数で指定してください。")?;
        candidate.insert("repeat_width".into(), width.into());
    }
    if scaled {
        let percent = request["percent"]
            .as_f64()
            .ok_or("押下倍率は2〜100%で指定してください。")?;
        // Authored press multiplier = percentage / 100. Retain the original value if the displayed input is unchanged.
        let scale = percent / 100.0;
        if pressed_transform(Affine::IDENTITY, scale).is_none() {
            return Err("押下倍率は2〜100%で指定してください。".into());
        }
        let original = request["original"].get("press_scale");
        let scale = original
            .filter(|_| request["initial_percent"].as_f64() == Some(percent))
            .cloned()
            .unwrap_or_else(|| json!(scale));
        candidate.insert("press_scale".into(), scale);
    }
    let mut states = candidate
        .remove("state")
        .and_then(|states| states.as_object().cloned())
        .unwrap_or_default();
    let selected: &[&str] = if scaled {
        &["idle"]
    } else {
        &["idle", "on push"]
    };
    for &state in selected {
        let mut fields = state_fields(&states, state);
        let source = replacements[state]
            .as_object()
            .ok_or("Missing button image")?;
        fields.extend(source.clone());
        if repeated {
            fields.insert(
                "repeat".into(),
                replacements[format!("{state}:repeat")].clone(),
            );
            if let Some(layout) = edit_edge_layout(state, &layouts[state], replacements)? {
                fields.insert("edge_layout".into(), layout);
            }
        }
        states.insert(state.into(), Value::Object(fields));
    }
    if scaled {
        let mut fields = state_fields(&states, "on push");
        for key in IMAGE_FIELDS {
            if let Some(value) = states["idle"].get(key) {
                fields.insert(key.into(), value.clone());
            }
        }
        states.insert("on push".into(), Value::Object(fields));
    }
    candidate.insert("state".into(), Value::Object(states));
    let result = Value::Object(candidate);
    button_appearance(&result, PathUse::Authoring).map_err(|error| format!("{error:?}"))?;
    Ok(result)
}

fn button_width(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .filter(|width| (1..=u64::from(MAX_SIDE)).contains(width))
        .map(|width| width as u32)
}

fn state_fields(states: &Map<String, Value>, state: &str) -> Map<String, Value> {
    let mut fields = states
        .get(state)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for key in IMAGE_FIELDS {
        fields.remove(key);
    }
    fields
}

fn edit_edge_layout(
    state: &str,
    layout: &Value,
    replacements: &Value,
) -> Result<Option<Value>, String> {
    match layout["mode"].as_str() {
        Some("left") => Ok(None),
        Some("right") => Ok(Some(json!({"mode":"right"}))),
        Some("separate") => Ok(Some(
            json!({"mode":"separate","right":replacements[format!("{state}:right")]}),
        )),
        Some("both") => {
            let label = if state == "idle" {
                "押下前"
            } else {
                "押下中"
            };
            let invalid = || format!("{label}：左右の端幅は1〜8192の整数で指定してください。");
            let left = button_width(&layout["left"]).ok_or_else(invalid)?;
            let right = button_width(&layout["right"]).ok_or_else(invalid)?;
            Ok(Some(json!({"mode":"both","left":left,"right":right})))
        }
        _ => Err("端画像の収録方式が不正です。".into()),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_button_split(width: u32) -> bool {
    SPLIT.set([0; 2]);
    if width < 2 {
        return false;
    }
    // The left half receives floor(width / 2); the right half receives the remaining pixels.
    let left = width / 2;
    SPLIT.set([left, width - left]);
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_button_split_value(index: usize) -> u32 {
    SPLIT.get()[index]
}
