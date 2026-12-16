use scene_logic::scroll::membership_index;
use scene_logic::visibility::{Graph, Node, Toggle, ToggleEvent};
use serde_json::Value;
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
    opens: BTreeSet<usize>,
}

struct Group {
    latched: Option<bool>,
    button_gate: bool,
    toggle_owners: BTreeSet<usize>,
}

struct Preview {
    entries: Vec<Entry>,
    groups: Vec<Group>,
}

struct Input {
    entries: Vec<InputEntry>,
    groups: Vec<InputGroup>,
}

struct InputEntry {
    reference: String,
    owner: Option<usize>,
    toggle: bool,
    button: bool,
    on: bool,
    events: Vec<Value>,
}

struct InputGroup {
    name: String,
    latched: Option<bool>,
    members: Vec<String>,
}

thread_local! {
    static DRAW_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static OPEN: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    static MEMBERSHIP: RefCell<Vec<Option<usize>>> = const { RefCell::new(Vec::new()) };
}

fn read_input(bytes: &[u8]) -> Result<Input, serde_json::Error> {
    type EntryRow = (String, Option<usize>, bool, bool, bool, Vec<Value>);
    type GroupRow = (String, Option<bool>, Vec<String>);
    let (entries, groups) = serde_json::from_slice::<(Vec<EntryRow>, Vec<GroupRow>)>(bytes)?;
    Ok(Input {
        entries: entries
            .into_iter()
            .map(
                |(reference, owner, toggle, button, on, events)| InputEntry {
                    reference,
                    owner,
                    toggle,
                    button,
                    on,
                    events,
                },
            )
            .collect(),
        groups: groups
            .into_iter()
            .map(|(name, latched, members)| InputGroup {
                name,
                latched,
                members,
            })
            .collect(),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_run() -> u32 {
    super::preview_layout::with_input(|bytes| {
        let Ok(input) = read_input(bytes) else {
            return 0;
        };
        let Some(preview) = assemble(&input) else {
            return 0;
        };
        let Ok((visible, open)) = resolve(&preview) else {
            return 0;
        };
        DRAW_ORDER.with_borrow_mut(|order| {
            order.clear();
            order.extend(
                visible
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, visible)| visible.then_some(index)),
            );
        });
        OPEN.replace(open);
        MEMBERSHIP.replace(preview.entries.iter().map(|entry| entry.group).collect());
        1
    })
}

fn assemble(input: &Input) -> Option<Preview> {
    let mut group_indices = BTreeMap::new();
    let mut groups: Vec<_> = input
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            group_indices.insert(group.name.as_str(), index);
            Group {
                latched: group.latched,
                button_gate: false,
                toggle_owners: BTreeSet::new(),
            }
        })
        .collect();
    let available = input
        .entries
        .iter()
        .map(|entry| entry.reference.as_str())
        .collect();
    let members: Vec<Vec<_>> = input
        .groups
        .iter()
        .map(|group| group.members.iter().map(String::as_str).collect())
        .collect();
    let membership = membership_index(
        &available,
        input
            .groups
            .iter()
            .zip(&members)
            .map(|(group, members)| (group.name.as_str(), members.as_slice())),
    )
    .map(|membership| {
        membership
            .into_iter()
            .map(|(reference, name)| (reference, group_indices[name]))
            .collect()
    })
    .unwrap_or_else(|_| {
        // An invalid draft remains editable. The first authored group retains ownership.
        let mut first = BTreeMap::new();
        for (index, members) in members.iter().enumerate() {
            for &reference in members {
                first.entry(reference).or_insert(index);
            }
        }
        first
    });
    let mut roots = BTreeMap::new();
    let mut by_reference: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (index, entry) in input.entries.iter().enumerate() {
        if entry
            .owner
            .is_some_and(|owner| owner >= input.entries.len())
        {
            return None;
        }
        if entry.owner.is_none() {
            roots.insert(entry.reference.as_str(), index);
        }
        by_reference
            .entry(entry.reference.as_str())
            .or_default()
            .push(index);
    }
    let entries = input
        .entries
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let mut entry = Entry {
                owner: input.owner,
                group: membership.get(input.reference.as_str()).copied(),
                toggle: input.toggle,
                on: input.on,
                targets: BTreeSet::new(),
                hides: BTreeSet::new(),
                opens: BTreeSet::new(),
            };
            for event in &input.events {
                let target = event["target"].as_str();
                let group = event["group"]
                    .as_str()
                    .and_then(|name| group_indices.get(name).copied());
                match event["type"].as_str() {
                    Some("show_existing") if input.toggle => {
                        if let Some(&target) = target
                            .and_then(|name| roots.get(name))
                            .filter(|&&target| target != index)
                        {
                            entry.targets.insert(target);
                        }
                    }
                    Some("hide") if input.toggle => {
                        if let Some(targets) = target.and_then(|name| by_reference.get(name)) {
                            entry.hides.extend(targets);
                        }
                    }
                    Some("show_scroll_group") if input.toggle => {
                        if let Some(group) = group {
                            groups[group].toggle_owners.insert(index);
                            entry.opens.insert(group);
                        }
                    }
                    Some("show_scroll_group" | "toggle_scroll_group") if input.button => {
                        if let Some(group) = group {
                            groups[group].button_gate = true;
                        }
                    }
                    _ => {}
                }
            }
            entry
        })
        .collect();
    Some(Preview { entries, groups })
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
    let runtime_events: Vec<Vec<_>> = events
        .iter()
        .zip(&preview.entries)
        .map(|(shown, entry)| {
            shown
                .iter()
                .copied()
                .chain(
                    entry
                        .opens
                        .iter()
                        .map(|&group| ToggleEvent::ShowGroup(&groups[group])),
                )
                .collect()
        })
        .collect();
    let strict_events: Vec<_> = runtime_events
        .iter()
        .zip(&preview.entries)
        .map(|(shown, entry)| {
            shown
                .iter()
                .copied()
                .chain(
                    entry
                        .hides
                        .iter()
                        .map(|&target| ToggleEvent::Hide(&identities[target])),
                )
                .collect()
        })
        .collect();
    if let Ok(strict) = preview_graph(
        preview,
        &identities,
        &groups,
        &strict_events,
        &BTreeSet::new(),
    ) {
        return Ok(resolve_graph(preview, strict, &identities, &groups));
    }

    // Drafts may temporarily target an embedded asset or themselves.
    let structural = preview_graph(preview, &identities, &groups, &events, &BTreeSet::new())?;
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
    if let Ok(graph) = preview_graph(preview, &identities, &groups, &runtime_events, &hidden) {
        return Ok(resolve_graph(preview, graph, &identities, &groups));
    }
    // Keep drafts containing a toggle that opens its own viewport editable.
    let visible_graph = preview_graph(preview, &identities, &groups, &events, &hidden)?;
    Ok(resolve_groups(
        preview,
        &visible_graph,
        &on,
        &identities,
        &groups,
    ))
}

fn resolve_graph<'a>(
    preview: &Preview,
    mut graph: Graph<'a>,
    identities: &[String],
    groups: &'a [String],
) -> (Vec<bool>, Vec<bool>) {
    graph.close_button_opened_groups(preview.groups.iter().zip(groups).filter_map(
        |(group, name)| {
            (group.button_gate && group.toggle_owners.is_empty()).then_some(name.as_str())
        },
    ));
    let overrides = preview
        .groups
        .iter()
        .zip(groups)
        .filter_map(|(group, name)| group.latched.map(|open| (name.as_str(), open)))
        .chain([(BLOCKED_GROUP, false)])
        .collect();
    let visible = graph.visibility(&graph.initial_on(), &overrides);
    (
        identities
            .iter()
            .map(|name| visible.nodes.contains(name.as_str()))
            .collect(),
        groups
            .iter()
            .map(|name| visible.groups[name.as_str()])
            .collect(),
    )
}

fn preview_graph<'a>(
    preview: &Preview,
    identities: &'a [String],
    groups: &'a [String],
    events: &'a [Vec<ToggleEvent<'a>>],
    hidden: &BTreeSet<usize>,
) -> Result<Graph<'a>, ()> {
    let nodes = preview
        .entries
        .iter()
        .zip(events)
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
pub extern "C" fn reach_draw_count() -> usize {
    DRAW_ORDER.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_draw_at(index: usize) -> usize {
    DRAW_ORDER.with_borrow(|order| order[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_open(index: usize) -> u32 {
    OPEN.with_borrow(|open| u32::from(open[index]))
}

#[unsafe(no_mangle)]
pub extern "C" fn reach_group(index: usize) -> i32 {
    MEMBERSHIP.with_borrow(|membership| {
        membership
            .get(index)
            .copied()
            .flatten()
            .and_then(|group| i32::try_from(group).ok())
            .unwrap_or(-1)
    })
}
