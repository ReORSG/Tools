'use strict';
function questMetadataPlacements(data){
 const entries=Object.entries(data).filter(([,wave])=>wave?.placement);
 const headers=entries.map(([name,wave])=>{
  const mode=wave.placement.mode;
  return [name,typeof mode==='string'?mode:null];
 });
 return toolsPreview('quest.editor_metadata_placements',{headers}).map(([index,key])=>{
  const [name,wave]=entries[index];
  return [name,key,wave.placement[key]];
 });
}
function readQuestMetadata(host,controls){
 const nodes=[...host.querySelectorAll('[data-meta-field]')];
 const ordered=nodes.map(node=>controls[Number(node.dataset.metaField)]);
 const fields=ordered.map((control,i)=>[control.kind,nodes[i].value]);
 let values;
 try{values=toolsPreview('quest.editor_metadata_values',{fields})}
 catch{
  // A failed batch transfer must still report the first invalid control.
  values=ordered.map(({key,kind},i)=>{
   try{return parseQuestStatusValue(key,kind,nodes[i].value)}
   catch(error){nodes[i].focus();throw error}
  });
 }
 if(values.error){
  nodes[values.index].focus();
  throw Error(ordered[values.index].key+': '+values.error);
 }
 return ordered.map((control,i)=>[control,values[i]]);
}
function openQuestMetadata(){
 const d=state.doc;if(!d)return;
 const controls=[];
 const select=(key,kind,value,location)=>{const i=controls.push({key,kind,location})-1;return questStatusFieldHTML(key,key,kind,value).replace(/id="quest-status-[^"]+" data-status-field="[^"]+"/,`data-meta-field="${i}"`);};
 let content='<p class="muted">敵分類は敵ID単位、bosstypeはWave内の主配置・候補Index単位です。表示値が未解決の場合は0を指定します。設定はQuest本体の保存で確定します。</p><h3>敵定義</h3><div class="table-scroll"><table><thead><tr><th>EnemyID</th><th>objecttype</th><th>animationeffect</th></tr></thead><tbody>';
 for(const [id,row] of Object.entries(d.data.enemy_status||{})){if(!row||typeof row!=='object')continue;content+=`<tr><td>${esc(id)}</td><td>${select('objecttype','objecttype',row.objecttype,['enemy_status',id])}</td><td>${select('animationeffect','animationeffect',row.animationeffect,['enemy_status',id])}</td></tr>`;}
 content+='</tbody></table></div><h3>配置別bosstype</h3><div class="table-scroll"><table><thead><tr><th>Wave</th><th>主配置 / 候補Index</th><th>EnemyID</th><th>bosstype</th></tr></thead><tbody>';
 for(const [wave,key,rows] of questMetadataPlacements(d.data)){
  for(const [idx,row] of Object.entries(rows||{})){
   if(!row||typeof row!=='object')continue;
   content+=`<tr><td>${esc(wave)}</td><td>${esc(idx)}</td><td>${esc(row.id)}</td><td>${select('bosstype','bosstype',row.bosstype,[wave,'placement',key,idx])}</td></tr>`;
  }
 }
 content+='</tbody></table></div>';
 modal('Quest分類・表示設定',content,host=>{
  if(state.doc!==d)throw Error('Questが切り替わりました。');
  const updates=readQuestMetadata(host,controls);
  changeDoc(doc=>{for(const [c,value] of updates){const row=c.location.reduce((obj,key)=>obj[key],doc);row[c.key]=value;}});
  renderQuest();return true;
 },'設定を反映');
}
