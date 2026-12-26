use super::schema::{action, arr, obj_mut, valid_name};
use crate::{motion, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, VecDeque};

pub(super) struct Ids {
    values: VecDeque<String>,
    used: BTreeSet<String>,
}

impl Ids {
    pub(super) fn new(project: &Value, ids: Vec<String>) -> Self {
        fn collect(v: &Value, out: &mut BTreeSet<String>) {
            match v {
                Value::Object(o) => {
                    for (k, v) in o {
                        if k == "id" || k == "stage_ids" {
                            if let Some(s) = v.as_str() {
                                out.insert(s.into());
                            }
                            if let Some(a) = v.as_array() {
                                for x in a {
                                    if let Some(s) = x.as_str() {
                                        out.insert(s.into());
                                    }
                                }
                            }
                        }
                        collect(v, out);
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        collect(x, out)
                    }
                }
                _ => {}
            }
        }
        let mut used = BTreeSet::new();
        collect(project, &mut used);
        Self {
            values: ids.into(),
            used,
        }
    }
    pub(super) fn take(&mut self) -> Result<String> {
        let id = self.values.pop_front().ok_or("新規IDが不足しています")?;
        if !valid_name(&id) || !self.used.insert(id.clone()) {
            return Err("新規IDが不正または重複".into());
        }
        Ok(id)
    }
    pub(super) fn many(&mut self, n: usize) -> Result<Vec<String>> {
        (0..n).map(|_| self.take()).collect()
    }
}

pub(super) fn ensure(p: &mut Value, ids: &mut Ids) -> Result<()> {
    let o = obj_mut(p)?;
    if !o.contains_key("base_presets") {
        let mut bases = Map::new();
        for key in ["normal_attack", "special_attack"] {
            let stages = action(key).ok_or("action不正")?;
            let n = stages.len();
            bases.insert(key.into(),json!({"id":format!("preset_{key}"),"action":key,"start_tick":0,"stages":stages,"stage_ids":ids.many(n)?,"wait_after_ticks":vec![0;n],"movement_after":vec![Value::Null;n],"loop_ends":{},"approved":false,"markers":[]}));
        }
        o.insert("base_presets".into(), Value::Object(bases));
    }
    for base in obj_mut(o.get_mut("base_presets").ok_or("base_presetsなし")?)?.values_mut() {
        let n = arr(&base["stages"])?.len();
        obj_mut(base)?
            .entry("movement_after")
            .or_insert(json!(vec![Value::Null; n]));
    }
    o.entry("character_overrides").or_insert(json!({}));
    let e = obj_mut(o.entry("editor").or_insert(json!({})))?;
    for (k, v) in [
        ("preset_key", "normal_attack"),
        ("edit_scope", "base"),
        ("character_id", ""),
        ("preview_actor_id", ""),
    ] {
        e.entry(k).or_insert(json!(v));
    }
    Ok(())
}

pub fn new_project(ids: Vec<String>) -> Result<Value> {
    let mut p = json!({"schema_version":1,"kind":"battle_motion_timing_project","timebase":{"ticks_per_second":60},"assets":{},"actors":[],"sequences":[],"markers":[],"stage_layout":{"status":"unverified","parameters":motion::default_stage_parameters(),"note":"敵＝画面左奥、味方＝画面右手前の初期仮配置。原作の測定値ではありません。"},"source_evidence":{"notes":"未検証。元Viewerとの一致検証は未実施。"},"editor":{"zoom":8.0,"reference_path":"","snap":1}});
    let mut id = Ids::new(&p, ids);
    ensure(&mut p, &mut id)?;
    Ok(p)
}
