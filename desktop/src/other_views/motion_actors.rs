use eframe::egui;
use serde_json::{Value, json};
use tools_desktop::Document;

#[derive(Default)]
pub struct ActorPanel {
    asset: String,
    armature: String,
    team: usize,
    actor: String,
    action: String,
}
impl ActorPanel {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        project: &mut Value,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        ui.collapsing("Motion assets and actors",|ui|{
            if ui.button("Import ExportJson").clicked()&&let Some(file)=rfd::FileDialog::new().set_directory(doc.root().join("assets")).add_filter("ExportJson",&["ExportJson","json"]).pick_file(){match tools_desktop::other_documents::import_asset(doc.root(),&file.to_string_lossy()){Ok(asset)=>{let id=new_ids("asset",1).remove(0);project["assets"][&id]=asset;self.asset=id;self.armature.clear();changed=true;},Err(error)=>*status=error}}
            if let Some(assets)=project["assets"].as_object(){egui::ComboBox::from_id_salt("motion-asset").selected_text(assets.get(&self.asset).and_then(|asset|asset["relative_path"].as_str()).unwrap_or("Select asset")).show_ui(ui,|ui|{for (id,asset) in assets{if ui.selectable_value(&mut self.asset,id.clone(),asset["relative_path"].as_str().unwrap_or(id)).changed(){self.armature.clear();}}});}
            if let Some(armatures)=project["assets"][&self.asset]["armatures"].as_object(){egui::ComboBox::from_id_salt("motion-armature").selected_text(&self.armature).show_ui(ui,|ui|{for name in armatures.keys(){ui.selectable_value(&mut self.armature,name.clone(),name);}});}
            ui.horizontal(|ui|{ui.selectable_value(&mut self.team,0,"Ally");ui.selectable_value(&mut self.team,1,"Enemy");});
            if ui.add_enabled(!self.asset.is_empty()&&!self.armature.is_empty(),egui::Button::new("Add actor")).clicked(){let team=if self.team==0{"ally"}else{"enemy"};let ids=new_ids("actor",1);match tools_core::motion_edit::edit(project,"new_actor",&json!({"asset_id":self.asset,"armature":self.armature,"team":team,"role":if self.team==0{"attacker"}else{"defender"}}),ids.clone()){Ok(next)=>{*project=next;self.actor=ids[0].clone();changed=true;},Err(error)=>*status=error}}
            if let Some(actors)=project["actors"].as_array(){egui::ComboBox::from_id_salt("motion-actor").selected_text(&self.actor).show_ui(ui,|ui|{for actor in actors{if let Some(id)=actor["id"].as_str(){ui.selectable_value(&mut self.actor,id.into(),actor["label"].as_str().unwrap_or(id));}}});}
            ui.horizontal(|ui|{ui.label("Action");ui.text_edit_singleline(&mut self.action);if ui.add_enabled(!self.actor.is_empty()&&!self.action.is_empty(),egui::Button::new("Create sequence")).clicked(){match tools_core::motion_edit::edit(project,"new_sequence",&json!({"actor_id":self.actor,"action":self.action}),new_ids("sequence",32)){Ok(next)=>{*project=next;changed=true;},Err(error)=>*status=error}}});
        });
        changed
    }
}
pub(super) fn new_ids(prefix: &str, count: usize) -> Vec<String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    (0..count)
        .map(|index| {
            format!(
                "{prefix}_{}",
                &tools_core::resource::sha256(
                    format!("{}:{stamp}:{index}", std::process::id()).as_bytes()
                )[..32]
            )
        })
        .collect()
}
