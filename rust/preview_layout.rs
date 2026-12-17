use scene_logic::edit::{AssetRef, Kind};
use serde_json::Value;
use std::cell::RefCell;

const VISUAL_REGISTRIES: [(&str, Kind); 5] = [
    ("image", Kind::Image),
    ("button", Kind::Button),
    ("toggle button", Kind::Toggle),
    ("window", Kind::Window),
    ("animation", Kind::Animation),
];

thread_local! {
    static LAYER_ORDER: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CHILDREN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ROOT_REGISTRY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static LAYER_TREE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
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
pub extern "C" fn preview_root_registry() -> usize {
    ROOT_REGISTRY.with_borrow_mut(Vec::clear);
    with_input(|buffer| {
        type RegistryInput = (Vec<Vec<(String, bool)>>, Vec<Value>, bool);
        let Ok((registries, order, authored)) = serde_json::from_slice::<RegistryInput>(buffer)
        else {
            return 0;
        };
        if registries.len() != VISUAL_REGISTRIES.len() {
            return 0;
        }
        let mut rows = Vec::new();
        for (group_index, (registry, &(group, kind))) in
            registries.iter().zip(&VISUAL_REGISTRIES).enumerate()
        {
            for (index, (name, object)) in registry.iter().enumerate() {
                if *object {
                    rows.push((
                        group_index,
                        index,
                        visual_reference(group, kind, name),
                        format!("{group}/{name}"),
                    ));
                }
            }
        }
        let refs: Vec<_> = rows.iter().map(|row| row.2.clone()).collect();
        let order: Vec<_> = if authored {
            scene_logic::document::draft_root_order(&refs, &order)
        } else {
            (0..rows.len()).collect()
        };
        let ordered: Vec<_> = order.into_iter().map(|index| &rows[index]).collect();
        let Ok(bytes) = serde_json::to_vec(&ordered) else {
            return 0;
        };
        let length = bytes.len();
        ROOT_REGISTRY.replace(bytes);
        length
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_root_registry_bytes() -> *const u8 {
    ROOT_REGISTRY.with_borrow(|bytes| bytes.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_layer_tree() -> usize {
    LAYER_TREE.with_borrow_mut(Vec::clear);
    with_input(|bytes| {
        type LayerInput = (Vec<String>, Vec<(String, Vec<String>)>);
        let Ok((references, groups)) = serde_json::from_slice::<LayerInput>(bytes) else {
            return 0;
        };
        // Use the preview's shared draft membership rules without applying event visibility.
        let entries: Vec<_> = references
            .iter()
            .map(|reference| {
                (
                    reference,
                    None::<usize>,
                    false,
                    false,
                    false,
                    Vec::<Value>::new(),
                )
            })
            .collect();
        let bindings: Vec<_> = groups
            .iter()
            .map(|(name, members)| (name, None::<bool>, members))
            .collect();
        let Ok(input) = serde_json::to_vec(&(entries, bindings)) else {
            return 0;
        };
        let Some(result) = scene_logic::document::draft_visibility(&input) else {
            return 0;
        };
        let mut children = vec![Vec::new(); groups.len()];
        let mut top = Vec::new();
        for (index, membership) in result.membership.into_iter().enumerate() {
            if let Some(group) = membership {
                if children[group].is_empty() && !groups[group].0.is_empty() {
                    top.push((true, group));
                }
                children[group].push(index);
                if !groups[group].0.is_empty() {
                    continue;
                }
            }
            top.push((false, index));
        }
        // Empty groups appear after the last root in authored group order.
        for (index, members) in children.iter().enumerate() {
            if members.is_empty() || groups[index].0.is_empty() {
                top.push((true, index));
            }
        }
        let Ok(bytes) = serde_json::to_vec(&(top, children)) else {
            return 0;
        };
        let length = bytes.len();
        LAYER_TREE.replace(bytes);
        length
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_layer_tree_bytes() -> *const u8 {
    LAYER_TREE.with_borrow(|bytes| bytes.as_ptr())
}

fn visual_reference(group: &str, kind: Kind, name: &str) -> String {
    if let Some(reference) = AssetRef::new(kind, name) {
        return reference.as_str().to_owned();
    }
    // Keep invalid draft names addressable so the editor can repair them.
    if kind == Kind::Animation {
        format!("animation.{name}")
    } else {
        format!("ui.{group}.{name}")
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_event_registry() -> usize {
    CHILDREN.with_borrow_mut(Vec::clear);
    with_input(|buffer| {
        let Ok(roots) = serde_json::from_slice::<Vec<Value>>(buffer) else {
            return 0;
        };
        let links = scene_logic::document::draft_show_links(&roots);
        let mut events: Vec<_> = roots.iter().collect();
        let mut children = Vec::with_capacity(links.len());
        for [owner, index] in links {
            let asset = &events[owner][index]["asset"];
            let reference = asset["group"].as_str().and_then(|group| {
                let (_, kind) = VISUAL_REGISTRIES.iter().find(|(name, _)| *name == group)?;
                Some(visual_reference(group, *kind, asset["name"].as_str()?))
            });
            children.push((owner, index, reference));
            events.push(&asset["data"]["events"]);
        }
        let Ok(bytes) = serde_json::to_vec(&children) else {
            return 0;
        };
        let length = bytes.len();
        CHILDREN.replace(bytes);
        length
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_event_registry_bytes() -> *const u8 {
    CHILDREN.with_borrow(|bytes| bytes.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_named_layout_run() -> i32 {
    with_input(|input| {
        let Ok(rows) = serde_json::from_slice::<Vec<(String, Option<usize>, Option<usize>)>>(input)
        else {
            return -1;
        };
        let (valid, order) = scene_logic::document::draft_visual_order(&rows);
        LAYER_ORDER.replace(order);
        i32::from(valid)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_layout_at(index: usize) -> usize {
    LAYER_ORDER.with_borrow(|order| order[index])
}
