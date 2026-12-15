use scene_logic::visibility::{Graph, Node, Toggle, ToggleEvent};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const BLOCKED_GROUP: &str = "preview-blocked";

struct Entry {
    owner: Option<usize>,
    toggle: bool,
    on: bool,
    targets: BTreeSet<usize>,
}

#[derive(Default)]
struct Preview {
    entries: Vec<Entry>,
    blocked: BTreeSet<usize>,
    visible: BTreeSet<usize>,
}

thread_local! {
    static PREVIEW: RefCell<Preview> = RefCell::new(Preview::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_start() {
    PREVIEW.set(Preview::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_node(owner: i32, toggle: u32, on: u32) {
    PREVIEW.with_borrow_mut(|preview| {
        preview.entries.push(Entry {
            owner: usize::try_from(owner).ok(),
            toggle: toggle != 0,
            on: on != 0,
            targets: BTreeSet::new(),
        })
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_link(owner: usize, target: usize) {
    PREVIEW.with_borrow_mut(|preview| preview.entries[owner].targets.insert(target));
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_block(index: usize) {
    PREVIEW.with_borrow_mut(|preview| preview.blocked.insert(index));
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_run() -> u32 {
    PREVIEW.with_borrow_mut(|preview| {
        let identities: Vec<_> = (0..preview.entries.len())
            .map(|index| index.to_string())
            .collect();
        let events: Vec<Vec<_>> = preview
            .entries
            .iter()
            .map(|entry| {
                entry
                    .targets
                    .iter()
                    .map(|&target| ToggleEvent::ShowExisting(&identities[target]))
                    .collect()
            })
            .collect();
        let nodes = preview
            .entries
            .iter()
            .zip(&events)
            .enumerate()
            .map(|(index, (entry, events))| {
                (
                    identities[index].as_str(),
                    Node {
                        owner: entry.owner.map(|owner| identities[owner].as_str()),
                        // Tools resolves its editor visibility rules before supplying these blocks.
                        scroll_group: preview.blocked.contains(&index).then_some(BLOCKED_GROUP),
                        toggle: entry.toggle.then_some(Toggle {
                            initial_on: entry.on,
                            exclusive_group: None,
                            events,
                        }),
                        background: false,
                    },
                )
            })
            .collect();
        preview.blocked.clear();
        let Ok(graph) = Graph::new(nodes, BTreeSet::from([BLOCKED_GROUP])) else {
            return 0;
        };
        let visible = graph.visibility(
            &graph.initial_on(),
            &BTreeMap::from([(BLOCKED_GROUP, false)]),
        );
        preview.visible = identities
            .iter()
            .enumerate()
            .filter_map(|(index, name)| visible.nodes.contains(name.as_str()).then_some(index))
            .collect();
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_visible(index: usize) -> u32 {
    PREVIEW.with_borrow(|preview| u32::from(preview.visible.contains(&index)))
}
