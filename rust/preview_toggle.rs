use scene_logic::visibility::{Graph, Node, Toggle};
use std::cell::RefCell;
use std::collections::BTreeSet;

thread_local! {
    static MEMBERS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn toggle_start() {
    MEMBERS.with_borrow_mut(Vec::clear);
}

#[unsafe(no_mangle)]
pub extern "C" fn toggle_member(on: u32) {
    MEMBERS.with_borrow_mut(|members| members.push(on != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn toggle_propose(selected: i32, exclusive: u32) -> u32 {
    MEMBERS.with_borrow_mut(|members| {
        let selected = usize::try_from(selected)
            .ok()
            .filter(|&index| index < members.len());
        if exclusive != 0 && (members.len() < 2 || selected.is_none()) {
            // Preserve editor interaction while an exclusive group's membership is incomplete.
            for (index, on) in members.iter_mut().enumerate() {
                *on = selected == Some(index);
            }
            return 1;
        }
        let Some(selected) = selected else {
            return 0;
        };
        let names: Vec<_> = (0..members.len()).map(|index| index.to_string()).collect();
        let on: BTreeSet<_> = names
            .iter()
            .zip(members.iter())
            .filter_map(|(name, on)| on.then_some(name.as_str()))
            .collect();
        let nodes = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    name.as_str(),
                    Node {
                        toggle: Some(Toggle {
                            // Graph construction requires one authored initial selection.
                            // The actual preview state is passed separately to the proposal.
                            initial_on: index == selected,
                            exclusive_group: (exclusive != 0).then_some("preview"),
                            events: &[],
                        }),
                        ..Node::default()
                    },
                )
            })
            .collect();
        let Ok(graph) = Graph::new(nodes, BTreeSet::new()) else {
            return 0;
        };
        let visible = graph.visibility(&on, &Default::default());
        let Ok(next) = graph.propose_toggle(&names[selected], true, &on, &visible) else {
            return 0;
        };
        for (name, value) in names.iter().zip(members.iter_mut()) {
            *value = next.contains(name.as_str());
        }
        1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn toggle_value(index: usize) -> u32 {
    MEMBERS.with_borrow(|members| u32::from(members.get(index).copied().unwrap_or(false)))
}
