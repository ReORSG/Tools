use super::*;
impl SceneEditor {
    pub(super) fn insert_panel(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        scene: &SceneDocument,
        value: &Value,
        status: &mut String,
    ) -> Option<Value> {
        use scene_logic::{
            asset::{AssetPath, PathUse},
            edit::Kind,
        };
        let mut result = None;
        ui.collapsing("Add asset",|ui|{
            let kinds=[("Image",Kind::Image),("Button",Kind::Button),("Toggle",Kind::Toggle),("Window",Kind::Window),("Animation",Kind::Animation)];
            egui::ComboBox::from_id_salt("new-kind").selected_text(kinds[self.create_kind].0).show_ui(ui,|ui|{for (index,(label,_)) in kinds.iter().enumerate(){ui.selectable_value(&mut self.create_kind,index,*label);}});
            ui.horizontal(|ui|{ui.label("Name");ui.text_edit_singleline(&mut self.create_name);});
            ui.horizontal(|ui|{ui.text_edit_singleline(&mut self.create_path);if ui.button("Choose material").clicked()&&let Some(file)=rfd::FileDialog::new().set_directory(doc.root().join("assets")).pick_file(){match tools_platform::path::relative(doc.root(),&file){Ok(path)=>self.create_path=format!("./{path}"),Err(error)=>*status=error.to_string()}}});
            let kind=kinds[self.create_kind].1;
            if kind==Kind::Animation{ui.label("Motion key");ui.text_edit_singleline(&mut self.create_key);}else if self.create_path.to_ascii_lowercase().ends_with(".plist"){ui.label("Sprite name");ui.text_edit_singleline(&mut self.create_sprite);}
            if ui.button("Register").clicked(){
                let create=(||->Result<Value,String>{
                    let path=AssetPath::new(&self.create_path,PathUse::Runtime).map_err(|e|format!("{e:?}"))?;
                    let reference=AssetRef::new(kind,&self.create_name).ok_or("Invalid asset name")?;
                    let mut record=serde_json::json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0});
                    let source=if path.is_one_of(&["plist"]){serde_json::json!({"source":{"type":"plist_sprite","plist":self.create_path,"sprite":self.create_sprite}})}else{serde_json::json!({"file":self.create_path,"uv":{"u0":0,"v0":0,"u1":1,"v1":1}})};
                    match kind{
                        Kind::Button=>record["state"]=serde_json::json!({"idle":source,"on push":source}),Kind::Toggle=>{record["state"]=serde_json::json!({"off":source,"on":source});record["default"]=serde_json::json!("off");},
                        Kind::Animation=>{record["file"]=serde_json::json!(self.create_path);record["key"]=serde_json::json!(self.create_key);crate::animation_view::Animation::load(doc.root(),&record)?;},
                        Kind::Window=>{record["file"]=serde_json::json!(self.create_path);let (pixels,_)=scene::image(doc.root(),scene_logic::asset::ImageSource::File{path,uv:None})?;let size=scene_logic::uv::TextureSize::new(pixels.size[0],pixels.size[1]).ok_or("Invalid texture")?;let window=scene_logic::document::window_conversion_defaults(&record,size).map_err(|e|format!("{e:?}"))?;record["size"]=serde_json::json!({"width":window.size[0],"height":window.size[1]});record["slice"]=serde_json::json!({"left":window.edges[0][0],"right":window.edges[0][1],"top":window.edges[1][0],"bottom":window.edges[1][1]});record["slice_mode"]=serde_json::json!(match window.mode{scene_logic::window::SliceMode::Nine=>"nine",scene_logic::window::SliceMode::Horizontal=>"horizontal",scene_logic::window::SliceMode::Vertical=>"vertical"});record["fill"]=serde_json::json!("repeat");record["alpha"]=serde_json::json!("source");},
                        Kind::Image=>{record.as_object_mut().unwrap().extend(source.as_object().unwrap().clone());},_=>return Err("Invalid asset kind".into())
                    }
                    if kind!=Kind::Animation{scene::resolve_visual(doc.root(),kind,&record,0)?;}
                    let next=scene.insert_root(&reference,record,scene_logic::layout::LoadingFlags::default()).map_err(|e|format!("{e:?}"))?;
                    self.selected=Some(reference);scene::edited_value(value,next)
                })();match create{Ok(next)=>{result=Some(next);status.clear();},Err(error)=>*status=error}
            }
        });
        result
    }
}
