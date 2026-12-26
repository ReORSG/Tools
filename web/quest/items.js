async function openQuestCatalogs(){
 const catalogue=await api('/api/quest/item-master-files');
 const paths=catalogue.files||[];
 if(!paths.length){notice('assets/ または out/ 内にCSVがありません。',true);return;}
 const selected=state.questItemMaster?.found?state.questItemMaster.path:'';
 modal('アイテムマスタ（CSV）を読み込む',`<div class="field"><label for="quest-master-file">CSVファイル</label><select id="quest-master-file">${paths.map(f=>`<option value="${esc(f.path)}" ${f.path===selected?'selected':''}>${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{
  const path=host.querySelector('#quest-master-file').value;
  const result=await api('/api/quest/item-master'+(path?'?path='+encodeURIComponent(path):''));
  state.questItemMaster=result;
  const referenced=await api('/api/quest/references',{document:state.doc.data,path:state.doc.path,item_master_path:result.path});
  const errors=referenced.findings.filter(f=>f.severity==='reference_error');
  notice(`アイテムCSV ${Object.keys(result.items).length}件を読み込みました。参照エラー ${errors.length}件。`);
  renderQuest();return true;
 },'読み込み');
}
