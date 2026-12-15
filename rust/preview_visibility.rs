use scene_logic::visibility::{Graph, Node, Toggle, ToggleEvent};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const BLOCKED_GROUP: &str = "preview-blocked";

struct Entry {
    owner: Option<usize>,
    group: Option<usize>,
    toggle: bool,
    on: bool,
    targets: BTreeSet<usize>,
    hides: BTreeSet<usize>,
}

struct Group {
    latched: Option<bool>,
    button_gate: bool,
    toggle_owners: BTreeSet<usize>,
}

#[derive(Default)]
struct Preview {
    entries: Vec<Entry>,
    groups: Vec<Group>,
    visible: Vec<bool>,
    open: Vec<bool>,
}

thread_local! {
    static PREVIEW: RefCell<Preview> = RefCell::new(Preview::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_start() {
    PREVIEW.set(Preview::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_node(owner: i32, group: i32, toggle: u32, on: u32) {
    PREVIEW.with_borrow_mut(|preview| {
        preview.entries.push(Entry {
            owner: usize::try_from(owner).ok(),
            group: usize::try_from(group).ok(),
            toggle: toggle != 0,
            on: on != 0,
            targets: BTreeSet::new(),
            hides: BTreeSet::new(),
        })
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_group(latched: i32) {
    PREVIEW.with_borrow_mut(|preview| {
        preview.groups.push(Group {
            latched: match latched {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
            button_gate: false,
            toggle_owners: BTreeSet::new(),
        })
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_link(owner: usize, target: usize, hide: u32) {
    PREVIEW.with_borrow_mut(|preview| {
        let entry = &mut preview.entries[owner];
        if hide == 0 {
            entry.targets.insert(target);
        } else {
            entry.hides.insert(target);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_group_gate(group: usize, owner: i32) {
    PREVIEW.with_borrow_mut(|preview| {
        let group = &mut preview.groups[group];
        if let Ok(owner) = usize::try_from(owner) {
            group.toggle_owners.insert(owner);
        } else {
            group.button_gate = true;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_run() -> u32 {
    PREVIEW.with_borrow_mut(|preview| {
        let Ok((visible, open)) = resolve(preview) else {
            return 0;
        };
        preview.visible = visible;
        preview.open = open;
        1
    })
}

fn resolve(preview: &Preview) -> Result<(Vec<bool>, Vec<bool>), ()> {
    let identities: Vec<_> = (0..preview.entries.len())
        .map(|index| index.to_string())
        .collect();
    let groups: Vec<_> = (0..preview.groups.len())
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
    let graph = |hidden: &BTreeSet<usize>| {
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
                        scroll_group: if hidden.contains(&index) {
                            Some(BLOCKED_GROUP)
                        } else {
                            entry.group.map(|group| groups[group].as_str())
                        },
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
        Graph::new(
            nodes,
            groups
                .iter()
                .map(String::as_str)
                .chain([BLOCKED_GROUP])
                .collect(),
        )
        .map_err(|_| ())
    };
    let structural = graph(&BTreeSet::new())?;
    let on = structural.initial_on();
    let shown = structural.visibility(&on, &BTreeMap::new());
    // Hide effects from structurally reachable toggles take precedence over
    // the viewport rules even when those owners will themselves be hidden.
    let hidden = preview
        .entries
        .iter()
        .enumerate()
        .filter(|(index, entry)| entry.on && shown.nodes.contains(identities[*index].as_str()))
        .flat_map(|(_, entry)| entry.hides.iter().copied())
        .collect();
    let visible_graph = graph(&hidden)?;
    Ok(resolve_groups(
        preview,
        &visible_graph,
        &on,
        &identities,
        &groups,
    ))
}

fn resolve_groups(
    preview: &Preview,
    graph: &Graph<'_>,
    on: &BTreeSet<&str>,
    identities: &[String],
    groups: &[String],
) -> (Vec<bool>, Vec<bool>) {
    // Preserve the editor's existing priority for latched controls and its
    // fixed point starting with every viewport open.
    let visibility = |open: &[bool]| {
        let overrides = groups
            .iter()
            .map(String::as_str)
            .zip(open.iter().copied())
            .chain([(BLOCKED_GROUP, false)])
            .collect();
        graph.visibility(on, &overrides)
    };
    let mut open = vec![true; groups.len()];
    for _ in 0..=groups.len() {
        let visible = visibility(&open);
        let next: Vec<_> = preview
            .groups
            .iter()
            .map(|group| {
                group.latched.unwrap_or_else(|| {
                    (!group.button_gate && group.toggle_owners.is_empty())
                        || group.toggle_owners.iter().any(|&owner| {
                            on.contains(identities[owner].as_str())
                                && visible.nodes.contains(identities[owner].as_str())
                        })
                })
            })
            .collect();
        if next == open {
            break;
        }
        open = next;
    }
    let visible = visibility(&open);
    (
        identities
            .iter()
            .map(|name| visible.nodes.contains(name.as_str()))
            .collect(),
        open,
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_visible(index: usize) -> u32 {
    PREVIEW.with_borrow(|preview| u32::from(preview.visible[index]))
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_open(index: usize) -> u32 {
    PREVIEW.with_borrow(|preview| u32::from(preview.open[index]))
}
