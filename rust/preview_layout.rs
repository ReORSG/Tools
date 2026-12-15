use scene_logic::{
    edit::{AssetRef, Kind},
    layout::{Definition, LoadingFlags, SceneLayout, Show},
};
use std::cell::RefCell;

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
