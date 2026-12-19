use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tools_platform::invoke;

#[derive(Default)]
pub struct QuestCatalog {
    root: PathBuf,
    index: Value,
    order: Vec<String>,
    selected: usize,
    title: String,
    labels: BTreeMap<String, String>,
}
impl QuestCatalog {
    pub fn label(&self, file: &str) -> Option<&str> {
        self.labels.get(file).map(String::as_str)
    }
    pub fn reload(&mut self, root: &Path) -> Result<(), String> {
        let previous = self.order.get(self.selected).cloned();
        let (index, _) = invoke(
            &json!({"operation":"quest_index","root":root}),
            std::io::empty(),
        )
        .map_err(|e| e.to_string())?;
        self.root = root.into();
        self.index = index;
        self.order = self.index["items"]
            .as_array()
            .ok_or("Invalid Quest index")?
            .iter()
            .filter_map(|row| row["path"].as_str().map(str::to_owned))
            .collect();
        self.labels = self.index["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                Some((
                    row["path"].as_str()?.to_owned(),
                    format!(
                        "{} {}",
                        row["id"],
                        row["title"].as_str().unwrap_or_default()
                    ),
                ))
            })
            .collect();
        self.selected = previous
            .and_then(|file| self.order.iter().position(|item| item == &file))
            .unwrap_or_default();
        self.title = self.index["items"][self.selected]["title"]
            .as_str()
            .unwrap_or_default()
            .into();
        Ok(())
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut String,
        editable: bool,
    ) -> bool {
        let mut refresh = false;
        egui::CollapsingHeader::new("Quest一覧管理").default_open(true).show(ui,|ui|{
            if (self.root!=root||self.index.is_null()||ui.button("一覧を更新").clicked())&&let Err(error)=self.reload(root){*status=error;return;}
            let rows=self.index["items"].as_array().map(Vec::as_slice).unwrap_or_default();
            if self.order.is_empty(){ui.label("クエストがありません");return;}
            egui::ScrollArea::vertical().max_height(160.0).show(ui,|ui|{for (index,file) in self.order.iter().enumerate(){let title=rows.iter().find(|row|row["path"]==*file).and_then(|row|row["title"].as_str()).unwrap_or_default();if ui.selectable_label(self.selected==index,format!("{file} {title}")).clicked(){self.selected=index;self.title=title.into();}}});
            ui.horizontal(|ui| {
                if ui.button("上へ移動").clicked()&&self.selected>0{self.order.swap(self.selected,self.selected-1);self.selected-=1;}
                if ui.button("下へ移動").clicked()&&self.selected+1<self.order.len(){self.order.swap(self.selected,self.selected+1);self.selected+=1;}
            });
            ui.text_edit_singleline(&mut self.title);
            if ui.add_enabled(editable,egui::Button::new("Save Quest title")).clicked(){let id=rows.iter().find(|row|row["path"]==self.order[self.selected]).map(|row|row["id"].clone()).unwrap_or(Value::Null);let result=invoke(&json!({"operation":"quest_title","root":root,"id":id,"title":self.title,"revision":self.index["revision"]}),std::io::empty()).map_err(|e|e.to_string()).and_then(|_|self.reload(root));*status=result.map(|_|"Quest title saved".into()).unwrap_or_else(|e|e);}
            if ui.add_enabled(editable&&self.index["reorder_locked"]!=true,egui::Button::new("Apply Quest order")).clicked()&&rfd::MessageDialog::new().set_title("Reorder Quests").set_description("Renumber the Quest files using the displayed order? Backups will be retained.").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
                let result=tools_desktop::backup_stamp().and_then(|stamp|{
                    let request=json!({"revision":self.index["revision"],"ordered_paths":self.order,"backup_id":format!("native_{stamp}_{}",std::process::id())});let encoded=serde_json::to_vec(&request).map_err(|e|e.to_string())?;invoke(&json!({"operation":"quest_reorder","root":root}),encoded.as_slice()).map_err(|e|e.to_string())?;self.reload(root)
                });match result{Ok(())=>{refresh=true;*status="Quest order saved".into();},Err(error)=>*status=error}
            }
        });
        refresh
    }
}
