'use strict';
const QUEST_ITEM_PICKER_PAGE_SIZE=250,QUEST_ENEMY_PICKER_PAGE_SIZE=350;
function pickerPagerMarkup(){return `<div class="ux-picker-pager"><span data-picker-count role="status"></span>${button('前へ','picker-prev','ghost mini')}${button('次へ','picker-next','ghost mini')}</div>`;}
function wirePagedPicker(input,list,entries,pageSize,markup,onChoose){
 const pager=list.parentElement.querySelector('.ux-picker-pager');
 const previous=pager.querySelector('[data-action=picker-prev]'),next=pager.querySelector('[data-action=picker-next]');
 let page=0;
 function draw(){
  const found=searchRows(entries,input.value,([id,name])=>`${id} ${name}`);
  const totalPages=Math.max(1,Math.ceil(found.length/pageSize));page=Math.min(page,totalPages-1);const start=page*pageSize;
  pager.querySelector('[data-picker-count]').textContent=`${found.length?start+1:0}～${Math.min(start+pageSize,found.length)} / ${found.length}件`;
  previous.disabled=page===0;next.disabled=page>=totalPages-1;
  list.innerHTML=found.slice(start,start+pageSize).map(markup).join('')||'<div class="blank">一致する候補がありません。</div>';
  list.querySelectorAll('button').forEach(b=>b.onclick=()=>onChoose(b));list.scrollTop=0;
 }
 previous.onclick=()=>{page--;draw();if(previous.disabled)next.disabled?input.focus():next.focus();};
 next.onclick=()=>{page++;draw();if(next.disabled)previous.focus();};
 input.oninput=()=>{page=0;draw();};
 input.onkeydown=e=>{if(e.isComposing)return;if(e.key==='ArrowDown'){const first=list.querySelector('button');if(first){e.preventDefault();first.focus();}}};
 list.onkeydown=e=>{if(e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;const rows=[...list.querySelectorAll('button')],index=rows.indexOf(e.target);if(index<0)return;const target=e.key==='ArrowUp'?(rows[index-1]||input):e.key==='ArrowDown'?(rows[index+1]||(!next.disabled?next:rows[index])):e.key==='Home'?rows[0]:e.key==='End'?rows.at(-1):null;if(target){e.preventDefault();target.focus();}};
 draw();
}
function openQuestItemPicker(mode,key){
 const master=state.questItemMaster;
 if(!master?.found){notice('アイテムCSVが未読み込みです。',true);return}
 const entries=Object.entries(master.items||{}).sort((a,b)=>Number(a[0])-Number(b[0]));
 modal('アイテムマスタから選択',`<div class="field"><label for="quest-search-item">アイテムID・名前で検索</label><input id="quest-search-item" autofocus></div>${pickerPagerMarkup()}<div id="quest-master-list" class="select-list scene-group-members"></div>`,null,'閉じる');
 const host=$('#modal-host'),input=host.querySelector('#quest-search-item'),list=host.querySelector('#quest-master-list');
 wirePagedPicker(input,list,entries,QUEST_ITEM_PICKER_PAGE_SIZE,([id,name])=>`<button type="button" class="list-item" data-item-id="${esc(id)}">${esc(id)}　${esc(name)}</button>`,button=>{
   const itemId=button.dataset.itemId;
   changeDoc(doc=>{const p=doc[state.questWave].placement;
    const enemy=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];
    if(!Object.hasOwn(enemy.drop,itemId))enemy.drop[itemId]={probability:.5,count:1};
   });
   closeDialog();renderQuest();
 });
}
async function openQuestBulkDrop(){
 if(!state.doc)return;
 modal('Drop重みの一括編集',`<div class="field-row"><div class="field"><label>対象</label><select id="bulk-scope"><option value="wave">現在のWave</option><option value="quest">全Wave</option></select></div>${field('bulk-item','Item ID（空欄は全既存Drop）','')}</div>
  <div class="field-row">${field('bulk-percent','重み（×100）','50')}${field('bulk-count','新規追加時の個数','1','number','min="1"')}</div>
  <div class="scene-checks"><label><input type="checkbox" id="bulk-add"> Item IDが無い敵へ追加</label></div>
  <div id="bulk-preview" class="notice">「対象を確認」で変更件数を確認してください。</div>
  <button class="btn mini secondary" id="bulk-plan" type="button">対象を確認</button>`,async host=>{
   const request={document:state.doc.data,scope:host.querySelector('#bulk-scope').value,wave:state.questWave,
    item_id:host.querySelector('#bulk-item').value,percentage:host.querySelector('#bulk-percent').value,
    count:host.querySelector('#bulk-count').value,add_missing:host.querySelector('#bulk-add').checked};
   const result=await api('/api/quest/drop-batch',{...request,apply:true});
   changeDoc(doc=>{Object.keys(doc).forEach(k=>delete doc[k]);Object.assign(doc,result.document)});
   renderQuest();notice(`${result.total}件のDropを変更しました。`);return true;
  },'変更する');
 const host=$('#modal-host');
 host.querySelector('#bulk-plan').onclick=()=>attempt(async()=>{
  const request={document:state.doc.data,scope:host.querySelector('#bulk-scope').value,wave:state.questWave,
   item_id:host.querySelector('#bulk-item').value,percentage:host.querySelector('#bulk-percent').value,
   count:host.querySelector('#bulk-count').value,add_missing:host.querySelector('#bulk-add').checked};
  const result=await api('/api/quest/drop-batch',request);
  const sample=result.changes.slice(0,10).map(x=>`${x.wave} / ${x.placement} / Item ${x.item_id}: ${x.action}`).join('、');
  host.querySelector('#bulk-preview').textContent=`${result.total}件の変更対象：${sample}${result.total>10?' ほか':''}`;
 });
}
function openQuestPasteDrops(mode,key){
 modal('DropのTSV貼り付け',`<p class="muted">1行：Item ID、重み（×100）、個数。タブ区切りで入力してください。</p><div class="field"><textarea id="quest-paste-text" rows="8" placeholder="301\t50\t1"></textarea></div><div class="scene-checks"><label><input id="quest-paste-replace" type="checkbox"> 現在のDropを置き換える</label></div>`,host=>{
  const parsed=toolsPreview('quest.editor_drop_tsv',{text:host.querySelector('#quest-paste-text').value});
  changeDoc(doc=>{const p=doc[state.questWave].placement,enemy=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];
   enemy.drop=host.querySelector('#quest-paste-replace').checked?parsed:{...enemy.drop,...parsed};});
  renderQuest();return true;
 },'貼り付け');
}

function questStatusInlineFields(enemyId){
 const status=state.doc.data.enemy_status?.[enemyId]||{};
 return `<div class="quest-inline-status">${QUEST_STATUS_FIELDS.map(([key,label,kind])=>
  `<label class="quest-inline-field"><span>${esc(label)} <span class="req">必須</span></span>${questStatusFieldHTML(key,label,kind,status[key],true)}</label>`
 ).join('')}</div>`;
}
// Enemy candidates are discovered from mini_<ID>_l.ExportJson files, never JSON masters.
function openQuestEnemySelection(mode,key,creating){
 const names=new Map();
 for(const entry of state.questEnemies.entries||[])names.set(String(entry.id),entry.name||'');
 const entries=[...names].sort((a,b)=>Number(a[0])-Number(b[0]));
 const html=`<div class="field"><label for="quest-pick-search">敵ID・素材名で検索</label><input id="quest-pick-search" placeholder="敵を検索" autofocus></div>${pickerPagerMarkup()}
  <div class="select-list quest-enemy-picker" id="quest-pick-list"></div>
  ${entries.length===0?'<p class="notice">敵素材がありません。assets/image/character/sprite/内のmini_&lt;ID&gt;_l.ExportJsonを確認してください。</p>':''}`;
 modal('敵を選択',html,null,'閉じる');
 const host=$('#modal-host'),input=host.querySelector('#quest-pick-search'),list=host.querySelector('#quest-pick-list');
 wirePagedPicker(input,list,entries,QUEST_ENEMY_PICKER_PAGE_SIZE,([id,name])=>`<button type="button" class="list-item" data-pick-enemy="${esc(id)}"><strong>${esc(id)}</strong> <small>${esc(name)}</small></button>`,button=>{
   const enemyId=Number(button.dataset.pickEnemy);
   changeDoc(doc=>{const placement=doc[state.questWave].placement;
    if(creating){
     if(mode==='fixed')placement.slots[key]={id:enemyId,multi:[],drop:{},bosstype:0};
     else placement.candidates.push({id:enemyId,drop:{},bosstype:0});
    }else{(mode==='fixed'?placement.slots[key]:placement.candidates[Number(key)]).id=enemyId;}
    ensureQuestStatus(doc,enemyId);
   });
   if(creating)state.questEnemyKey=mode==='fixed'?String(key):String(state.doc.data[state.questWave].placement.candidates.length-1);
   closeDialog();renderQuest();
 });
}
function questSlotRows(key,enemy){
 const slots=state.doc.data[state.questWave].placement.slots;
 // Preserve String.includes coercion while the user corrects a malformed draft.
 const values=multi=>typeof multi==='string'
  ?Array.from({length:9},(_,i)=>i+1).filter(slot=>multi.includes(slot))
  :multi??[];
 const others=Object.entries(slots).filter(([owner])=>owner!==key)
  .map(([owner,value])=>[Number(owner),values(value.multi)]);
 return toolsPreview('quest.editor_multi_rows',{selected:Number(key),multi:values(enemy.multi),others});
}
function toggleQuestSlot(multi,slot,checked){
 if(Array.isArray(multi)&&multi.every(Number.isSafeInteger)){
  return toolsPreview('quest.editor_multi_toggle',{multi,slot,checked});
 }
 // Invalid drafts may contain string tokens or live objects. Preserve JS identity and coercion.
 const values=new Set(multi);
 checked?values.add(slot):values.delete(slot);
 return [...values].sort((a,b)=>a-b);
}
function renderQuestEnemy(mode,enemy){const target=$('#quest-enemy-editor');if(!enemy){target.innerHTML='<div class="notice" style="margin-top:12px">敵を選択すると詳細を編集できます。</div>';return}const key=state.questEnemyKey;target.innerHTML=`<hr class="item-separator"><h3>選択中の敵：${esc(key)}</h3><div class="field-row">${field('enemy-id','敵ID',enemy.id,'text','readonly')}${button('敵を選択','quest-change-enemy','secondary mini')}${button('削除','quest-remove-enemy','danger mini')}</div><div class="quest-sprite-bar"><strong>キャラクター表示</strong><span class="muted">${esc(questEnemySpritePath(enemy.id).split('/').pop()||'対応する素材なし')}</span><img id="quest-sprite-preview" data-enemy-id="${esc(enemy.id)}" alt="敵のアニメーション参照画像" hidden></div><div class="quest-status-summary"><div class="field-row">${questStatusInlineFields(String(enemy.id))}</div><span class="muted">${state.doc.data.enemy_status?.[String(enemy.id)]?(questStatusMissingKeys(state.doc.data.enemy_status[String(enemy.id)]).length?'必須項目を入力してください':'共通ステータスを参照'):'enemy_statusが未登録です'}</span></div><div class="field"><label for="quest-status-bosstype">配置別 bosstype（1～3はボス確定Drop）</label>${questStatusFieldHTML('bosstype','bosstype','bosstype',enemy.bosstype)}</div>${mode==='fixed'?`<h3>追加占有マス</h3><div class="quest-multi-grid">${questSlotRows(key,enemy).map(({slot,checked,occupied,disabled})=>{return `<label class="quest-multi-cell"><input type="checkbox" data-multi-slot="${slot}" ${checked?'checked':''} ${disabled?'disabled':''}><span>${slot}${occupied?' 使用中':''}</span></label>`}).join('')}</div>`:''}<h3>ドロップ候補</h3><p class="muted">重みは0～100（JSONは0～1）。通常枠は合計100未満なら不成立あり。ボス枠は正の重みから1件確定抽選します。</p><div class="toolbar">${button('TSV貼付','quest-paste-drop','ghost mini')}${button('アイテム一覧','quest-catalog-enemy','ghost mini')}</div><div class="table-scroll"><table><thead><tr><th>アイテムID / 名前</th><th>重み（×100）</th><th>個数</th><th></th></tr></thead><tbody>${Object.entries(enemy.drop||{}).map(([item,val])=>`<tr data-drop="${esc(item)}"><td><strong>${esc(item)}</strong><small class="quest-item-name">${esc(state.questItemMaster?.items?.[item] ?? (state.questItemMaster?.found?'マスタ未登録':'マスタ未読込'))}</small></td><td><input data-drop-field="probability" type="number" min="0" max="100" step="any" value="${esc(Number(val.probability)*100)}"></td><td><input data-drop-field="count" type="number" min="1" max="9007199254740991" step="1" value="${esc(val.count)}"></td><td>${button('削除','remove-drop','danger mini')}</td></tr>`).join('')}</tbody></table></div><div class="toolbar" style="margin-top:10px">${button('＋ ドロップ追加','quest-add-drop','secondary mini')}</div>`;
 $('[data-action=quest-change-enemy]').onclick=()=>openQuestEnemySelection(mode,key,false);
 target.querySelectorAll('[data-inline-status]').forEach(node=>node.onchange=()=>{
  try{
   const statusKey=node.dataset.inlineStatus;
   const schema=QUEST_STATUS_FIELDS.find(([name])=>name===statusKey);
   const value=parseQuestStatusValue(schema[1],schema[2],node.value);
   if(['skill1','skill2'].includes(statusKey)&&duplicateQuestSkillIds(value,state.doc.data.enemy_status?.[String(enemy.id)]?.[statusKey==='skill1'?'skill2':'skill1']))throw Error('Skill1とSkill2に同一の非ゼロIDを指定できません。');
   changeDoc(doc=>{ensureQuestStatus(doc,enemy.id)[statusKey]=value});
   node.setCustomValidity('');node.classList.remove('invalid');
   const warning=target.querySelector('[data-status-warning]');
   if(warning)warning.textContent=questStatusMissingKeys(state.doc.data.enemy_status[String(enemy.id)]).length?'必須項目を入力してください':'共通ステータスを参照';
  }catch(error){node.setCustomValidity(error.message);node.classList.add('invalid');notice(error.message,true)}
 });
 $('[data-action=quest-paste-drop]').onclick=()=>openQuestPasteDrops(mode,key);
 $('[data-action=quest-catalog-enemy]').onclick=()=>openQuestItemPicker(mode,key);
 updateQuestSprite(enemy.id);
 const mutateEnemy=fn=>changeDoc(doc=>{const p=doc[state.questWave].placement;const value=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];fn(value,p)});
 const boss=target.querySelector('#quest-status-bosstype');boss.onchange=()=>{try{mutateEnemy(v=>{v.bosstype=parseQuestStatusValue('bosstype','bosstype',boss.value)});boss.setCustomValidity('');}catch(error){boss.setCustomValidity(error.message);notice(error.message,true);}};
 target.querySelectorAll('[data-multi-slot]').forEach(node=>node.onchange=()=>{const slot=Number(node.dataset.multiSlot);mutateEnemy(v=>{
  v.multi=toggleQuestSlot(v.multi||[],slot,node.checked);
 });renderQuest()});
 $('[data-action=quest-remove-enemy]').onclick=()=>askConfirm('敵の削除','選択した敵をWaveから削除します。',()=>{changeDoc(doc=>{const p=doc[state.questWave].placement;if(mode==='fixed')delete p.slots[key];else p.candidates.splice(Number(key),1)});state.questEnemyKey=null;renderQuest()});
 target.querySelectorAll('[data-drop]').forEach(row=>{
  row.querySelectorAll('[data-drop-field]').forEach(i=>i.onchange=()=>{let value;const field=i.dataset.dropField;try{value=field==='count'?parseQuestRewardCount(i.value):toolsPreview('quest.editor_percent',{raw:i.value})}catch(error){notice(error.message,true);renderQuest();return}mutateEnemy(v=>{v.drop[row.dataset.drop][field]=value});renderQuest()});
  row.querySelector('[data-action=remove-drop]').onclick=()=>{mutateEnemy(v=>delete v.drop[row.dataset.drop]);renderQuest()}
 });
 $('[data-action=quest-add-drop]').onclick=()=>askText('Dropを追加','Item ID（追加後に名前を表示）','301',value=>{if(!/^[1-9]\d*$/.test(value)||Number(value)>4294967295)return notice('Item IDは1～4294967295の整数を指定してください。',true),false;if(enemy.drop[value])return notice('同じItem IDが登録されています。',true),false;mutateEnemy(v=>v.drop[value]={probability:.5,count:1});renderQuest();return true});
}
