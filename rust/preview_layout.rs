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
            return 1;
        }
        let Some(order) = order(&layout.entries) else {
            return 0;
        };
        layout.ordered_entries.clone_from(&layout.entries);
        layout.order = order;
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_at(index: usize) -> usize {
    LAYOUT.with_borrow(|layout| layout.order[index])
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
