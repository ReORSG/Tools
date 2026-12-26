'use strict';
function ensureQuestStatus(doc,enemyId){
 if(!doc.enemy_status||typeof doc.enemy_status!=='object'||Array.isArray(doc.enemy_status))doc.enemy_status={};
 const id=String(enemyId);
 if(!Object.hasOwn(doc.enemy_status,id))doc.enemy_status[id]={animationeffect:0};
 return doc.enemy_status[id];
}
function questStatusMissingKeys(status){
 return missingQuestStatusFields([status])[0];
}
function missingQuestStatusFields(statuses){
 return toolsPreview('quest.editor_missing_status_fields',{statuses});
}
function questStatusReferences(doc){
 return new Set(toolsPreview('quest.editor_status_references',{document:doc}));
}
function openQuestStatusIndex(){
 const doc=state.doc?.data;if(!doc)return;
 const statusIndex=toolsPreview('quest.editor_status_index',{document:doc});
 const refs=new Set(statusIndex.references);
 const ids=new Set([...Object.keys(doc.enemy_status||{}),...refs]);
 const sorted=[...ids].sort((a,b)=>a.localeCompare(b,'ja',{numeric:true}));
 const rows=sorted.map(id=>{
  const registered=Object.hasOwn(doc.enemy_status||{},id),used=refs.has(id);
  const count=statusIndex.missing[id]??QUEST_STATUS_FIELDS.length;
  const status=registered
   ?'Gold: '+esc(doc.enemy_status[id]?.gold??'未入力')+(count?' / 未入力'+count+'件':' / 入力済み')
   :'未登録';
  return `<div class="quest-status-index-item" data-status-entry="${esc(id)}"><button class="list-item" type="button" data-status-id="${esc(id)}"><strong>Enemy ${esc(id)}</strong><small>${status}${used?' / Waveで使用中':' / 未使用'}</small></button>${!used&&registered?button('削除','quest-status-delete','danger mini',`data-status-delete="${esc(id)}"`):''}</div>`;
 });
 const content=`<div class="toolbar"><input id="quest-status-search" placeholder="敵IDで検索" aria-label="敵ID検索">${button('新しい敵IDを登録','quest-status-new','secondary mini')}</div><div class="select-list quest-status-index">${rows.join('')||'<div class="blank">敵ステータスは未登録です。</div>'}</div>`;
 modal('敵ステータス',content,null,'閉じる');
 const host=$('#modal-host');host.querySelector('.dialog').classList.add('quest-status-dialog');
 host.querySelector('[data-action=quest-status-new]').onclick=()=>{
  askText('敵ステータスを追加','敵ID','9001',value=>{
   if(!validEditorId('enemy',value)){notice('敵IDの形式が不正です。',true);return false}
   if(Object.hasOwn(state.doc.data.enemy_status||{},value)){notice('登録済みの敵IDです。',true);return false}
   changeDoc(doc=>ensureQuestStatus(doc,Number(value)));renderQuest();openQuestStatusEditor(value);return true;
  });
 };
 host.querySelectorAll('[data-status-id]').forEach(node=>node.onclick=()=>openQuestStatusEditor(node.dataset.statusId));
 host.querySelector('#quest-status-search').oninput=e=>{const q=e.target.value.trim();host.querySelectorAll('[data-status-entry]').forEach(node=>{node.hidden=!node.dataset.statusEntry.includes(q)})};
 host.querySelectorAll('[data-status-delete]').forEach(node=>node.onclick=()=>{
  const id=node.dataset.statusDelete;
  askConfirm('未使用ステータスを削除',`Enemy ${id} のステータス定義を削除します。`,()=>{
   if(questStatusReferences(state.doc.data).has(id)){notice('Waveで使用中の敵ステータスは削除できません。',true);return false}
   changeDoc(doc=>{delete doc.enemy_status[id]});renderQuest();return true;
  });
 });
}
const QUEST_ATTRIBUTES=[['斬',0],['突',1],['打',2],['遠',3]];
const QUEST_STATUS_FIELDS=[
 ['attribute','属性','attribute'],['hp','HP','number'],['attack','攻撃','number'],
 ['defense','防御','number'],['speed','速度','speed'],
 ['skill1','スキル1','identifier'],['skill2','スキル2','identifier'],
 ['gold','Gold（敵1体）','gold'],['objecttype','敵分類 (objecttype)','objecttype'],['animationeffect','攻撃演出番号 (animationeffect)','animationeffect']
];
function questStatusFieldHTML(key,label,kind,existing,inline=false){
 const value=existing===undefined||existing===null?'':String(existing);
 const identifier=inline?`data-inline-status="${key}"`:`id="quest-status-${key}" data-status-field="${key}"`;
 if(kind==='objecttype'||kind==='bosstype'){
  const choices=kind==='objecttype'?[["","未分類（保存不可）"],[0,"通常敵 (0)"],[1,"richbox (1)"],[2,"poorbox (2)"]]:[[0,"通常 (0)"],[1,"通常 (1)"],[2,"人型ボス (2)"],[3,"大型ボス (3)"]];
  const options=choices.map(([code,name])=>`<option value="${esc(code)}" ${String(code)===value?'selected':''}>${esc(name)}</option>`).join('');
  const unknown=!choices.some(([code])=>String(code)===value);
  return `<select ${identifier} aria-label="${esc(label)}">${unknown?`<option value="${esc(value)}" selected>不正値 ${esc(value)}</option>`:''}${options}</select>`;
 }
 if(kind==='animationeffect')return `<input ${identifier} type="text" inputmode="numeric" value="${esc(value)}" placeholder="未解決は0" aria-label="${esc(label)}">`;
 if(kind==='attribute'){
  const options=QUEST_ATTRIBUTES.map(([name,code])=>`<option value="${code}" ${value===String(code)?'selected':''}>${name}</option>`).join('');
  const unknown=value!==''&&!QUEST_ATTRIBUTES.some(([,code])=>String(code)===value);
  return `<select ${identifier} aria-label="${esc(label)}" required><option value="" ${value===''?'selected':''}>選択してください</option>${unknown?`<option value="${esc(value)}" selected>未対応コード ${esc(value)}</option>`:''}${options}</select>`;
 }
 if(kind==='speed'){
  const codes=state.questSpeedCodes.entries||[];
  const options=codes.map(entry=>`<option value="${esc(entry.value)}" ${value===String(entry.value)?'selected':''}>${esc(entry.label)}</option>`).join('');
  const unknown=value!==''&&!codes.some(entry=>String(entry.value)===value);
  const unknownOption=unknown?`<option value="${esc(value)}" selected>未定義（内部値 ${esc(value)}）</option>`:'';
  return `<select ${identifier} aria-label="${esc(label)}" required><option value="" ${value===''?'selected':''}>${codes.length?'選択してください':'速度ランクを取得できません'}</option>${unknownOption}${options}</select>`;
 }
 const numeric=kind==='number'||kind==='gold';
 const type=numeric?'number':'text',extra=numeric?(kind==='gold'?'min="0" max="4294967295" step="1"':'min="0" step="any"'):'';
 return `<input ${identifier} type="${type}" value="${esc(value)}" ${extra} required autocomplete="off" aria-label="${esc(label)}">`;
}
function parseQuestRewardCount(raw){
 return toolsPreview('quest.editor_reward_count',{text:String(raw)});
}
function parseQuestStatusValue(key,kind,raw){
 try{return toolsPreview('quest.editor_status_value',{kind,raw:String(raw)});}
 catch(error){throw Error(`${key}: ${error.message}`);}
}
function duplicateQuestSkillIds(first,second){
 return toolsPreview('quest.editor_duplicate_skills',{first:String(first),second:String(second)});
}
function readQuestStatusEdit(host,status,initialValues){
 const controls=QUEST_STATUS_FIELDS.map(([key])=>host.querySelector('#quest-status-'+key));
 const fields=QUEST_STATUS_FIELDS.map(([key,,kind],i)=>{
  const raw=controls[i].value;
  const field={key,kind,raw};
  if(raw===initialValues[key]&&typeof status[key]==='string'){
   field.initial=initialValues[key];
   field.original=status[key];
  }
  return field;
 });
 function invalid(index,message){
  controls[index].focus();
  throw Error(QUEST_STATUS_FIELDS[index][1]+': '+message);
 }
 let result;
 try{result=toolsPreview('quest.editor_status_edit',{fields})}
 catch{
  // Isolate transport errors (e.g. an unpaired surrogate) to the offending control.
  const updated={};
  fields.forEach((field,i)=>{
   let item;
   try{item=toolsPreview('quest.editor_status_edit',{fields:[field]})}
   catch(error){invalid(i,error.message)}
   if(item.error)invalid(i,item.error);
   Object.assign(updated,item.updated);
  });
  return {updated,duplicate:duplicateQuestSkillIds(updated.skill1,updated.skill2)};
 }
 if(result.error)invalid(result.index,result.error);
 return result;
}
function openQuestStatusEditor(enemyId){
 const doc=state.doc?.data;if(!doc)return;
 const current=doc.enemy_status?.[enemyId];
 const status=current&&typeof current==='object'&&!Array.isArray(current)?current:{};
 const missing=questStatusMissingKeys(status);
 const initialValues={};
 const fields=QUEST_STATUS_FIELDS.map(([key,label,kind])=>
  `<div class="field"><label for="quest-status-${key}">${esc(label)} <span aria-label="必須">*</span></label>${questStatusFieldHTML(key,label,kind,status[key])}</div>`
 ).join('');
 const content=`<div class="field-row">${field('quest-status-enemy-id','敵ID',enemyId,'text','readonly')}</div>${missing.length?`<div class="notice" role="status">必須項目が${missing.length}件未入力です。すべて入力すると保存できます。</div>`:''}<div class="quest-status-fixed-fields">${fields}</div><p class="muted">Skill IDは0（未所持）または1～4294967294。編集用文字列は保持し、公開時は正規10進IDのみ解決します。</p>`;
 modal(`敵 ${enemyId} のステータス`,content,host=>{
  const {updated,duplicate}=readQuestStatusEdit(host,status,initialValues);
  if(duplicate)throw Error('Skill1とSkill2に同一の非ゼロIDを指定できません。');
  changeDoc(data=>{if(!data.enemy_status)data.enemy_status={};data.enemy_status[enemyId]=updated});
  renderQuest();return true;
 },'設定を反映');
 const host=$('#modal-host');host.querySelector('.dialog').classList.add('quest-status-dialog');
 for(const [key] of QUEST_STATUS_FIELDS)initialValues[key]=host.querySelector(`#quest-status-${key}`).value;
}

// Generates only existing Quest schema fields. Preview never writes a file.
