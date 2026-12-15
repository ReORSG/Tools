use scene_logic::{
    edit::{AssetRef, Kind},
    layout::{Definition, LoadingFlags, SceneLayout, Show},
};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq)]
struct Entry {
    owner: Option<usize>,
    layer: usize,
    toggle: bool,
}

#[derive(Default)]
struct PreviewLayout {
    entries: Vec<Entry>,
    ordered_entries: Vec<Entry>,
    order: Vec<usize>,
    draft_only: bool,
}

thread_local! {
    static LAYOUT: RefCell<PreviewLayout> = RefCell::new(PreviewLayout::default());
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CHILDREN: RefCell<Vec<[usize; 2]>> = const { RefCell::new(Vec::new()) };
    static ROOT_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn with_input<T>(read: impl FnOnce(&[u8]) -> T) -> T {
    INPUT.with_borrow(|buffer| read(buffer))
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_buffer(length: usize) -> *mut u8 {
    if length > scene_logic::json::MAX_JSON_BYTES {
        return std::ptr::null_mut();
    }
    INPUT.with_borrow_mut(|buffer| {
        buffer.resize(length, 0);
        buffer.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_roots_read() -> i32 {
    INPUT.with_borrow(|buffer| {
        let Ok((references, order)) = serde_json::from_slice::<(Vec<String>, Vec<Value>)>(buffer)
        else {
            return -1;
        };
        let positions: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .filter_map(|(index, name)| Some((name.as_str()?, index)))
            .collect();
        ROOT_ORDER.with_borrow_mut(|sorted| {
            sorted.clear();
            sorted.extend(0..references.len());
            // Stable sorting keeps registry order for roots not placed in the draft.
            sorted.sort_by_key(|&index| {
                positions
                    .get(references[index].as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        });
        i32::try_from(references.len()).unwrap_or(-1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_root_at(index: usize) -> usize {
    ROOT_ORDER.with_borrow(|order| order[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_events_read() -> i32 {
    INPUT.with_borrow(|buffer| {
        let Ok(roots) = serde_json::from_slice::<Vec<Value>>(buffer) else {
            return -1;
        };
        CHILDREN.with_borrow_mut(|children| {
            children.clear();
            for (owner, events) in roots.iter().enumerate() {
                append_children(events, owner, roots.len(), 0, children);
            }
            i32::try_from(children.len()).unwrap_or(-1)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_event_child(index: usize, field: usize) -> usize {
    CHILDREN.with_borrow(|children| children[index][field])
}

fn append_children(
    events: &Value,
    owner: usize,
    root_count: usize,
    depth: usize,
    children: &mut Vec<[usize; 2]>,
) {
    const MAX_PREVIEW_DEPTH: usize = 8;
    if depth >= MAX_PREVIEW_DEPTH {
        return;
    }
    let Some(events) = events.as_array() else {
        return;
    };
    for (index, event) in events.iter().enumerate() {
        let asset = &event["asset"];
        let group = asset["group"].as_str().unwrap_or_default();
        if event["type"] != "show"
            || !matches!(
                group,
                "image" | "button" | "toggle button" | "window" | "animation"
            )
            || !asset["data"].is_object()
        {
            continue;
        }
        let child = root_count + children.len();
        children.push([owner, index]);
        if group == "toggle button" {
            append_children(
                &asset["data"]["events"],
                child,
                root_count,
                depth + 1,
                children,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_start() {
    LAYOUT.with_borrow_mut(|layout| layout.entries.clear());
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_add(owner: i32, layer: i32, toggle: u32) {
    LAYOUT.with_borrow_mut(|layout| {
        layout.entries.push(Entry {
            owner: usize::try_from(owner).ok(),
            layer: usize::try_from(layer).unwrap_or(usize::MAX),
            toggle: toggle != 0,
        });
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_run() -> u32 {
    LAYOUT.with_borrow_mut(|layout| {
        if layout.entries == layout.ordered_entries {
            return u32::from(!layout.draft_only);
        }
        let Some(order) = order(&layout.entries) else {
            return 0;
        };
        layout.ordered_entries.clone_from(&layout.entries);
        layout.order = order;
        layout.draft_only = false;
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_at(index: usize) -> usize {
    LAYOUT.with_borrow(|layout| layout.order[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_run_draft() {
    LAYOUT.with_borrow_mut(|layout| {
        if layout.entries != layout.ordered_entries {
            let strict = order(&layout.entries);
            layout.draft_only = strict.is_none();
            layout.order = strict.unwrap_or_else(|| draft_order(&layout.entries));
            layout.ordered_entries.clone_from(&layout.entries);
        }
    });
}

fn draft_order(entries: &[Entry]) -> Vec<usize> {
    let mut slots = vec![None; entries.len()];
    let mut roots = Vec::new();
    let mut unplaced = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if entry.owner.is_none() {
            roots.push(index);
        } else if let Some(slot @ None) = slots.get_mut(entry.layer) {
            *slot = Some(index);
        } else {
            unplaced.push(index);
        }
    }
    // Drafts retain the first claimant to an absolute slot. Fill gaps in
    // root order, then append children whose slot was missing or occupied.
    let mut remaining = roots.into_iter().chain(unplaced);
    slots
        .into_iter()
        .map(|slot| {
            slot.or_else(|| remaining.next())
                .expect("one entry per slot")
        })
        .collect()
}

fn order(entries: &[Entry]) -> Option<Vec<usize>> {
    let identities: Vec<_> = (0..entries.len()).collect();
    let mut children = (0..entries.len()).map(|_| Vec::new()).collect::<Vec<_>>();
    let mut roots = Vec::new();
    for (index, entry) in entries.iter().enumerate().rev() {
        // Drafts may temporarily reuse names. Editor identity is the entry index.
        let kind = if entry.toggle {
            Kind::Toggle
        } else {
            Kind::Image
        };
        let definition = Definition {
            reference: AssetRef::new(kind, &index.to_string())?,
            data: &identities[index],
            shows: std::mem::take(&mut children[index]),
        };
        if let Some(owner) = entry.owner {
            if owner >= index {
                return None;
            }
            children[owner].push(Show {
                definition,
                layer: entry.layer,
                loading: LoadingFlags::default(),
            });
        } else {
            roots.push(definition);
        }
    }
    roots.reverse();
    let root_order: Vec<_> = roots.iter().map(|entry| entry.reference.clone()).collect();
    let layout = SceneLayout::build(&roots, &root_order, &[], &[]).ok()?;
    Some(
        layout
            .layers
            .iter()
            .map(|reference| *layout.nodes[reference].data)
            .collect(),
    )
}
