#[cfg(target_arch = "wasm32")]
mod browser {
    use serde_json::json;
    use std::cell::RefCell;
    use tools_core::{dispatch, json as strict_json};

    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_input(length: usize) -> *mut u8 {
        if length > strict_json::MAX_JSON_BYTES {
            return std::ptr::null_mut();
        }
        INPUT.with_borrow_mut(|input| {
            input.resize(length, 0);
            input.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_invoke() -> usize {
        let result = INPUT.with_borrow(|input| {
            strict_json::parse(input, strict_json::MAX_JSON_BYTES)
                .and_then(|request| dispatch::invoke(&request))
        });
        let reply = match result {
            Ok(data) => json!({"ok":true,"data":data}),
            Err(error) => json!({"ok":false,"error":error}),
        };
        OUTPUT.with_borrow_mut(|output| {
            *output = serde_json::to_vec(&reply).unwrap_or_default();
            output.len()
        })
    }

    /// Search the host's display labels in order and return one byte per row.
    #[unsafe(no_mangle)]
    pub extern "C" fn tools_search() -> usize {
        INPUT.with_borrow(|input| {
            let Ok((query, labels)) = serde_json::from_slice::<(String, Vec<String>)>(input) else {
                return 0;
            };
            let query = tools_core::SearchQuery::browser(&query);
            OUTPUT.with_borrow_mut(|out| {
                out.clear();
                out.extend(
                    labels
                        .iter()
                        .map(|label| u8::from(query.matches_normalized(label))),
                );
                out.len()
            })
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn tools_output() -> *const u8 {
        OUTPUT.with_borrow(|output| output.as_ptr())
    }
}

fn main() {}
