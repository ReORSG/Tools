'use strict';
function clearRewardFields(host){
 return [...host.querySelectorAll('[data-clear-reward]')].map(row=>[
  row.querySelector('[data-reward-id]').value.trim(),row.querySelector('[data-reward-count]').value
 ]);
}
function readClearRewardRows(host,master){
 const rows=clearRewardFields(host);
 const item_ids=master?.found?rows.map(([id])=>id).filter(id=>Object.hasOwn(master.items,id)):undefined;
 return toolsPreview('quest.editor_rewards',{rows,item_ids});
}
function clearRewardTableHTML(){return `<p class="muted">初回クリア時のみ付与します。空欄の一覧は報酬なし（[]）。同じItem IDの複数明細も保持します。Dropの4枠には含めません。</p><div class="table-scroll"><table><thead><tr><th>Item ID / 名称</th><th>個数</th><th>操作</th></tr></thead><tbody data-reward-rows></tbody></table></div><div class="toolbar">${button('報酬を追加','add-clear-reward','secondary mini')}<span class="muted" data-reward-summary></span></div><div class="field"><label>Item ID・名称で検索して追加</label><input data-reward-search placeholder="IDまたは名称" autocomplete="off"><div class="select-list" data-reward-results style="max-height:140px;overflow:auto"></div></div>`;}
function rewardSearchMatches(items,query){
 const matches=[];
 for(const entry of Object.entries(items)){
  const [id,name]=entry;
  if(!(id+' '+name).toLowerCase().includes(query))continue;
  matches.push(entry);
  if(matches.length===50)break;
 }
 return matches;
}
function wireClearRewardTable(host,initial,masterProvider,onChange=()=>{}){
 const body=host.querySelector('[data-reward-rows]'),search=host.querySelector('[data-reward-search]'),results=host.querySelector('[data-reward-results]');
 const refresh=()=>{
  const items=masterProvider()?.items||{};
  for(const row of body.querySelectorAll('[data-clear-reward]')){const id=row.querySelector('[data-reward-id]').value;row.querySelector('[data-reward-name]').textContent=items[id]??(id?'マスター未確認':'');}
  host.querySelector('[data-reward-summary]').textContent=`${body.children.length}明細`;
  const q=search.value.trim().toLowerCase();
  results.innerHTML=q?rewardSearchMatches(items,q).map(([id,name])=>`<button type="button" class="list-item" data-reward-choice="${esc(id)}">${esc(id)} ${esc(name)}</button>`).join('')||'<div class="muted">一致するItemがありません。</div>':'';
 };
 const add=(row={item_id:'',count:1},focus=false)=>{const tr=document.createElement('tr');tr.dataset.clearReward='';tr.innerHTML=`<td><input data-reward-id inputmode="numeric" aria-label="報酬Item ID" value="${esc(row?.item_id??'')}"><small data-reward-name class="muted"></small></td><td><input data-reward-count inputmode="numeric" aria-label="報酬個数" value="${esc(row?.count??'')}"></td><td>${button('削除','remove-clear-reward','danger mini')}</td>`;body.append(tr);refresh();if(focus)tr.querySelector('[data-reward-id]').focus();};
 const replace=rows=>{body.replaceChildren();for(const row of rows||[])add(row);refresh();};
 host.querySelector('[data-action=add-clear-reward]').onclick=()=>{add(undefined,true);onChange();};
 body.addEventListener('input',()=>{refresh();onChange();});
 body.addEventListener('click',e=>{const b=e.target.closest('[data-action=remove-clear-reward]');if(b){b.closest('tr').remove();refresh();onChange();}});
 search.oninput=refresh;results.onclick=e=>{const b=e.target.closest('[data-reward-choice]');if(b){add({item_id:b.dataset.rewardChoice,count:1});search.value='';refresh();onChange();}};
 replace(initial);return {replace,refresh};
}
function openQuestClearRewards(){
 const d=state.doc;if(!d)return;
 modal('初回クリア報酬',clearRewardTableHTML(),host=>{
  const rows=readClearRewardRows(host,state.questItemMaster);
  changeDoc(doc=>doc.clear_rewards=rows);renderQuest();return true;
 },'設定を反映');
 const host=$('#modal-host');wireClearRewardTable(host,Array.isArray(d.data.clear_rewards)?d.data.clear_rewards:[],()=>state.questItemMaster);
}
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
