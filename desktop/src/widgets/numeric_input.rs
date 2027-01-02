use eframe::egui::{self, emath::Numeric};

#[derive(Clone, Default)]
struct SaveRequest {
    error: Option<String>,
}

fn save_id() -> egui::Id {
    egui::Id::new("document-numeric-save")
}

pub(crate) fn begin_save(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(save_id(), SaveRequest::default()));
}

pub(crate) fn reject_save(ui: &egui::Ui, message: &str) {
    ui.data_mut(|data| {
        if let Some(mut request) = data.remove_temp::<SaveRequest>(save_id()) {
            request.error.get_or_insert_with(|| message.to_owned());
            data.insert_temp(save_id(), request);
        }
    });
}

pub(crate) fn finish_save(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|data| data.remove_temp::<SaveRequest>(save_id()))
        .and_then(|request| request.error)
}

fn saving_focused(response: &egui::Response) -> bool {
    response.has_focus()
        && response
            .ctx
            .data(|data| data.get_temp::<SaveRequest>(save_id()).is_some())
}

pub(crate) struct NumericResponse {
    pub response: egui::Response,
    changed: bool,
}

impl NumericResponse {
    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn hovered(&self) -> bool {
        self.response.hovered()
    }
}

#[derive(Clone)]
struct DragDraft<T> {
    source: T,
    value: T,
    valid: bool,
}

/// Let the widget edit a temporary value, so arrow keys can step the typed number.
pub(crate) fn drag<T: Numeric + Send + Sync>(
    ui: &mut egui::Ui,
    value: &mut T,
    configure: impl for<'a> FnOnce(egui::DragValue<'a>) -> egui::DragValue<'a>,
) -> NumericResponse {
    let id = ui.next_auto_id();
    let draft_id = id.with("numeric-drag-draft");
    let stored = ui.data_mut(|data| data.get_temp::<DragDraft<T>>(draft_id));
    let stale = stored.as_ref().is_some_and(|draft| draft.source != *value);
    if stale {
        ui.memory_mut(|memory| memory.surrender_focus(id));
    }
    let mut draft = stored
        .filter(|draft| draft.source == *value)
        .unwrap_or(DragDraft {
            source: *value,
            value: *value,
            valid: true,
        });
    let previous = *value;
    let focused = ui.memory(|memory| memory.has_focus(id));
    let stepped = focused
        && ui.input(|input| {
            input.modifiers == egui::Modifiers::NONE
                && (input.key_pressed(egui::Key::ArrowUp)
                    || input.key_pressed(egui::Key::ArrowDown))
        });
    let valid = std::cell::Cell::new(draft.valid);
    let mut field = egui::DragValue::new(&mut draft.value).custom_parser(|text| {
        if stale {
            return None;
        }
        let normalized: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| if c == '−' { '-' } else { c })
            .collect();
        let parsed = normalized
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite());
        valid.set(parsed.is_some());
        parsed
    });
    if T::INTEGRAL {
        field = field.speed(1.0);
    }
    let response = ui.add(configure(field));
    let cancel = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape));
    draft.valid = valid.get();
    if ui.is_enabled() && !cancel && (stepped || !response.has_focus() || saving_focused(&response))
    {
        if draft.valid {
            *value = draft.value;
            draft.source = *value;
        } else {
            reject_save(ui, "数値の入力を確認してください。");
        }
    }
    let has_focus = response.has_focus();
    ui.data_mut(|data| {
        data.remove::<DragDraft<T>>(draft_id);
        if has_focus && !cancel {
            data.insert_temp(draft_id, draft);
        }
    });
    NumericResponse {
        response,
        changed: previous != *value,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Unit,
    Unsigned,
    Hundredth,
}

impl Step {
    fn advance(self, text: &str, delta: i128) -> Option<String> {
        use tools_core::decimal::Decimal;
        let text = text.trim();
        let (raw, suffix) = text
            .strip_suffix('%')
            .map_or((text, ""), |raw| (raw.trim(), "%"));
        let number = Decimal::parse(raw).ok()?;
        let places = match self {
            Self::Hundredth => 2,
            Self::Unit | Self::Unsigned => 0,
        };
        let plain = number.plain().ok()?;
        let precision = plain
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());
        let scale = u32::try_from(precision).ok()?.max(places);
        // Scale to an integer: next = (value * 10^scale + delta * 10^(scale-places)) / 10^scale.
        let units = number
            .shift(i64::from(scale))
            .ok()?
            .plain()
            .ok()?
            .parse::<i128>()
            .ok()?;
        let increment = delta.checked_mul(10_i128.checked_pow(scale - places)?)?;
        let mut updated = units.checked_add(increment)?;
        if !matches!(self, Self::Unit) {
            updated = updated.max(0);
        }
        let mut output = Decimal::parse(&updated.to_string())
            .ok()?
            .shift(-i64::from(scale))
            .ok()?
            .plain()
            .ok()?;
        output.push_str(suffix);
        Some(output)
    }
}

pub(crate) struct TextEditResult {
    pub response: egui::Response,
    pub commit: bool,
    pub cancel: bool,
    pub stepped: bool,
}

/// For already buffered numeric strings, consume vertical arrows before the text editor.
pub(crate) fn edit_text(
    ui: &mut egui::Ui,
    text: &mut String,
    step: Step,
    configure: impl for<'a> FnOnce(egui::TextEdit<'a>) -> egui::TextEdit<'a>,
) -> TextEditResult {
    let id = ui.next_auto_id();
    let focused = ui.is_enabled() && ui.memory(|memory| memory.has_focus(id));
    let mut stepped = false;
    if focused {
        let delta = ui.input_mut(|input| {
            input.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) as i128
                - input.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) as i128
        });
        if delta != 0
            && let Some(next) = step.advance(text, delta)
        {
            stepped = next != *text;
            *text = next;
        }
    }
    let response = ui.add(configure(egui::TextEdit::singleline(text).id(id)));
    let cancel = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape));
    let commit = ui.is_enabled()
        && !cancel
        && (stepped || response.lost_focus() || saving_focused(&response));
    TextEditResult {
        response,
        commit,
        cancel,
        stepped,
    }
}

#[derive(Clone, Default)]
struct TextDraft {
    source: String,
    text: String,
}

/// Preserve incomplete input independently of the document or CSV row.
pub(crate) fn deferred_text(
    ui: &mut egui::Ui,
    value: &mut String,
    step: Step,
    configure: impl for<'a> FnOnce(egui::TextEdit<'a>) -> egui::TextEdit<'a>,
) -> NumericResponse {
    let id = ui.next_auto_id().with("numeric-draft");
    let mut draft = ui
        .data_mut(|data| data.remove_temp::<TextDraft>(id))
        .filter(|draft| draft.source == *value)
        .unwrap_or_else(|| TextDraft {
            source: value.clone(),
            text: value.clone(),
        });
    let result = edit_text(ui, &mut draft.text, step, configure);
    let changed = result.commit && *value != draft.text;
    if changed {
        value.clone_from(&draft.text);
        draft.source.clone_from(value);
    }
    if result.cancel {
        draft.text.clone_from(value);
    }
    if result.response.has_focus() || draft.text != *value {
        ui.data_mut(|data| data.insert_temp(id, draft));
    }
    NumericResponse {
        response: result.response,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, mut show: impl FnMut(&mut egui::Ui)) {
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(ui);
                });
            },
        );
    }

    fn replace(text: &str) -> Vec<egui::Event> {
        vec![
            key(egui::Key::A, egui::Modifiers::COMMAND),
            egui::Event::Text(text.into()),
        ]
    }

    fn press(key_code: egui::Key) -> Vec<egui::Event> {
        vec![key(key_code, egui::Modifiers::NONE)]
    }

    fn drag_field(ui: &mut egui::Ui, value: &mut u32) -> NumericResponse {
        drag(ui, value, |field| field.range(0..=1000))
    }

    fn text_field(ui: &mut egui::Ui, value: &mut String) -> NumericResponse {
        deferred_text(ui, value, Step::Unsigned, |field| field)
    }

    #[test]
    fn drag_steps_the_buffered_value_and_enter_commits_replacement() {
        let ctx = egui::Context::default();
        let mut value = 25;
        frame(&ctx, vec![], |ui| {
            drag_field(ui, &mut value).response.request_focus()
        });
        for events in [replace("12"), vec![egui::Event::Text("3".into())]] {
            frame(&ctx, events, |ui| {
                assert!(!drag_field(ui, &mut value).changed())
            });
            assert_eq!(value, 25);
        }
        frame(&ctx, press(egui::Key::ArrowUp), |ui| {
            assert!(drag_field(ui, &mut value).changed())
        });
        assert_eq!(value, 124);
        frame(&ctx, replace("80"), |ui| {
            assert!(!drag_field(ui, &mut value).changed())
        });
        frame(&ctx, press(egui::Key::Enter), |ui| {
            assert!(drag_field(ui, &mut value).changed())
        });
        assert_eq!(value, 80);
    }

    #[test]
    fn escape_discards_the_drag_draft() {
        let ctx = egui::Context::default();
        let mut value = 80;
        frame(&ctx, vec![], |ui| {
            drag_field(ui, &mut value).response.request_focus()
        });
        frame(&ctx, replace("99"), |ui| {
            assert!(!drag_field(ui, &mut value).changed())
        });
        frame(&ctx, press(egui::Key::Escape), |ui| {
            assert!(!drag_field(ui, &mut value).changed())
        });
        assert_eq!(value, 80);
    }

    #[test]
    fn numeric_text_buffers_incomplete_values_and_commits_steps() {
        let ctx = egui::Context::default();
        let mut value = "150".to_owned();
        frame(&ctx, vec![], |ui| {
            text_field(ui, &mut value).response.request_focus()
        });
        frame(&ctx, replace("12"), |ui| {
            assert!(!text_field(ui, &mut value).changed())
        });
        assert_eq!(value, "150");
        frame(&ctx, press(egui::Key::ArrowDown), |ui| {
            assert!(text_field(ui, &mut value).changed())
        });
        assert_eq!(value, "11");
        frame(&ctx, replace("99"), |ui| {
            assert!(!text_field(ui, &mut value).changed())
        });
        frame(&ctx, press(egui::Key::Enter), |ui| {
            assert!(text_field(ui, &mut value).changed())
        });
        assert_eq!(value, "99");
    }

    #[test]
    fn save_commits_focused_input_and_rejects_invalid_drag_text() {
        let ctx = egui::Context::default();
        let mut text = "1".to_owned();
        frame(&ctx, vec![], |ui| {
            text_field(ui, &mut text).response.request_focus()
        });
        frame(&ctx, replace("42"), |ui| {
            assert!(!text_field(ui, &mut text).changed())
        });
        frame(&ctx, vec![], |ui| {
            begin_save(&ctx);
            let field = text_field(ui, &mut text);
            assert!(field.response.has_focus() && field.changed());
            assert_eq!(finish_save(&ctx), None);
        });
        assert_eq!(text, "42");

        let ctx = egui::Context::default();
        let mut value = 25;
        frame(&ctx, vec![], |ui| {
            drag_field(ui, &mut value).response.request_focus()
        });
        for (input, valid) in [("-", false), ("83", true)] {
            frame(&ctx, replace(input), |ui| {
                assert!(!drag_field(ui, &mut value).changed())
            });
            frame(&ctx, vec![], |ui| {
                begin_save(&ctx);
                assert_eq!(drag_field(ui, &mut value).changed(), valid);
                assert_eq!(finish_save(&ctx).is_none(), valid);
            });
            assert_eq!(value, if valid { 83 } else { 25 });
        }
    }

    #[test]
    fn exact_numeric_strings_preserve_large_ids_and_decimal_steps() {
        assert_eq!(
            Step::Unsigned.advance("9007199254740991", 1).as_deref(),
            Some("9007199254740992")
        );
        assert_eq!(Step::Unsigned.advance("0", -1).as_deref(), Some("0"));
        assert_eq!(Step::Hundredth.advance("1.09", 1).as_deref(), Some("1.1"));
        assert_eq!(Step::Unit.advance("-0.25", -1).as_deref(), Some("-1.25"));
        assert_eq!(Step::Unit.advance("-", 1), None);
    }
}
