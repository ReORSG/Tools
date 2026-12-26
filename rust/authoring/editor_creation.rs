use scene_logic::{
    document::{SceneDocument, ToggleGrouping},
    edit::{AssetRef, Kind},
    geometry::{SCENE_HEIGHT, SCENE_WIDTH},
    layout::LoadingFlags,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) struct ExclusivePlacement<'a> {
    pub group: &'a str,
    pub prefix: &'a str,
    pub count: u64,
    pub initial: u64,
    pub position: [f64; 2],
    pub source: &'a Value,
}

pub(super) fn insert_exclusive(
    scene: &SceneDocument,
    placement: ExclusivePlacement<'_>,
) -> Result<(SceneDocument, Vec<String>, String), String> {
    let ExclusivePlacement {
        group,
        prefix,
        count,
        initial,
        position: [px, py],
        source,
    } = placement;
    if !(2..=12).contains(&count)
        || !(1..=count).contains(&initial)
        || !source.is_object()
        || prefix.is_empty()
        || group.is_empty()
    {
        return Err("Invalid toggle creation input".into());
    }
    if scene
        .assets
        .ui
        .toggle
        .values()
        .any(|record| record["group"] == group)
    {
        return Err("Toggle group already exists".into());
    }
    let names: Vec<_> = (1..=count)
        .map(|number| format!("{prefix}_{number}"))
        .collect();
    let mut next = scene.clone();
    const SPACING: f64 = 144.0;
    // Center the row on the requested position: x = px + (i - (count - 1) / 2) × spacing.
    for (index, name) in names.iter().enumerate() {
        let reference = AssetRef::new(Kind::Toggle, name).ok_or("Invalid toggle name")?;
        let x = px + (index as f64 - (count as f64 - 1.0) / 2.0) * SPACING;
        let record = json!({
            "px": round_editor_coordinate(x, SCENE_WIDTH),
            "py": round_editor_coordinate(py, SCENE_HEIGHT),
            "sx": 1, "sy": 1, "rotate": 0, "default": "off",
            "state": {"off": source, "on": source},
        });
        next = next
            .insert_root(&reference, record, LoadingFlags::default())
            .map_err(|error| format!("{error:?}"))?;
    }
    let selected = names[(initial - 1) as usize].clone();
    next = next
        .configure_toggle_group(
            &names.iter().map(String::as_str).collect(),
            ToggleGrouping::Exclusive {
                group,
                initial: &selected,
            },
            &BTreeMap::new(),
        )
        .map_err(|error| format!("{error:?}"))?;
    Ok((next, names, selected))
}

fn round_editor_coordinate(value: f64, extent: f64) -> i64 {
    let clamped = value.clamp(-extent / 2.0, extent / 2.0);
    // Math.round rounds negative half-integers toward positive infinity.
    if clamped.fract() == -0.5 {
        clamped.ceil() as i64
    } else {
        clamped.round() as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_placement_centers_the_row_and_sets_one_initial_toggle() {
        let scene = SceneDocument::from_value(json!({"version":2,"scene":"sample","assets":{"bgm":{},"se":{},"background":{},"animation":{},"ui":{"image":{},"button":{},"toggle button":{},"window":{}}},"asset_order":[],"critical":[],"prefetch":[]}),None).unwrap();
        let source = json!({"file":"./assets/ui/test.png","uv":{"u0":0,"v0":0,"u1":1,"v1":1}});
        let (next, names, initial) = insert_exclusive(
            &scene,
            ExclusivePlacement {
                group: "switch_1",
                prefix: "switch",
                count: 3,
                initial: 2,
                position: [0.0, 20.0],
                source: &source,
            },
        )
        .unwrap();
        assert_eq!(initial, "switch_2");
        assert_eq!(names.len(), 3);
        assert_eq!(next.assets.ui.toggle["switch_1"]["px"], -144);
        assert_eq!(next.assets.ui.toggle["switch_2"]["px"], 0);
        assert_eq!(next.assets.ui.toggle["switch_3"]["px"], 144);
        assert_eq!(next.assets.ui.toggle["switch_2"]["default"], "on");
        assert_eq!(next.assets.ui.toggle["switch_1"]["default"], "off");
        assert_eq!(next.assets.ui.toggle["switch_3"]["default"], "off");
    }
}
