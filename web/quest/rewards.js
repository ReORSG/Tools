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
 const makeRow=(row={item_id:'',count:1})=>{
  const tr=document.createElement('tr');
  tr.dataset.clearReward='';
  tr.innerHTML=`<td><input data-reward-id inputmode="numeric" aria-label="報酬Item ID" value="${esc(row?.item_id??'')}"><small data-reward-name class="muted"></small></td><td><input data-reward-count inputmode="numeric" aria-label="報酬個数" value="${esc(row?.count??'')}"></td><td>${button('削除','remove-clear-reward','danger mini')}</td>`;
  return tr;
 };
 const replace=rows=>{
  const fragment=document.createDocumentFragment();
  for(const row of rows||[])fragment.append(makeRow(row));
  body.replaceChildren(fragment);
  refresh();
 };
 host.querySelector('[data-action=add-clear-reward]').onclick=()=>{
  const tr=makeRow();
  body.append(tr);
  refresh();
  tr.querySelector('[data-reward-id]').focus();
  onChange();
 };
 body.addEventListener('input',()=>{refresh();onChange();});
 body.addEventListener('click',e=>{const b=e.target.closest('[data-action=remove-clear-reward]');if(b){b.closest('tr').remove();refresh();onChange();}});
 search.oninput=refresh;results.onclick=e=>{const b=e.target.closest('[data-reward-choice]');if(b){body.append(makeRow({item_id:b.dataset.rewardChoice,count:1}));search.value='';refresh();onChange();}};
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
