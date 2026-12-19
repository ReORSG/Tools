'use strict';
function renderQuest(){const d=state.doc?.data;if(!d)return;const waves=toolsPreview('quest.editor_wave_keys',{document:d});if(!waves.includes(state.questWave))state.questWave=waves[0];const w=d[state.questWave]||{placement:{mode:'fixed',slots:{}}};const p=w.placement||{};const mode=p.mode||'fixed';const enemies=toolsPreview('quest.wave_enemies',{wave:w});const occupied=toolsPreview('quest.occupied_slots',{wave:w});
 $('#editor').innerHTML=docToolbar('quest')+`<p class="muted">初回クリア報酬：${Array.isArray(d.clear_rewards)?d.clear_rewards.length+'明細':'未定義（初回クリア報酬で設定）'}</p><div class="field-row"><div class="field" style="max-width:210px"><label>ウェーブ</label><select id="quest-wave">${opt(waves,state.questWave)}</select></div>${button('ウェーブ追加','quest-add-wave')}${button('複製','quest-copy-wave','ghost mini')}${button('前へ','quest-wave-up','ghost mini')}${button('後へ','quest-wave-down','ghost mini')}${button('ウェーブ削除','quest-delete-wave','danger')}${button('敵ステータス','quest-status-index','secondary mini')}${button('アイテムマスタ（CSV）','quest-catalogs','ghost mini')}${button('Drop一括編集','quest-bulk-drop','secondary mini')}</div><div class="field-row"><span class="muted">配置方法</span><select id="quest-mode"><option value="fixed" ${mode==='fixed'?'selected':''}>固定配置</option><option value="auto" ${mode==='auto'?'selected':''}>自動配置</option></select></div><div class="split"><div><h3>3×3配置（奥 → 手前）</h3>${mode==='fixed'?`<div class="grid-board" id="quest-grid">${[9,8,7,6,5,4,3,2,1].map(slot=>{const owner=occupied[slot]===undefined?null:[occupied[slot],enemies[occupied[slot]]];return `<button class="grid-tile ${owner?'active':''}" data-quest-slot="${slot}"><strong>${slot}</strong><span>${owner?'Enemy '+esc(owner[1].id):'＋ 配置'}</span></button>`}).join('')}</div><p class="muted">空マスをクリックしてEnemy IDを追加できます。</p>`:`<div class="field-row">${field('auto-min','最小出現数',p.min_count??1,'number','min=1')}${field('auto-max','最大出現数',p.max_count??1,'number','min=1')}</div><p class="muted">自動配置は出現候補を管理します。配置マスは確定しません。</p>`}</div><div><div class="panel-heading"><h3>敵とドロップ</h3>${mode==='auto'?button('敵候補を追加','quest-add-candidate','secondary mini'):''}</div><div id="quest-enemy-list" class="select-list">${Object.entries(enemies).map(([key,enemy])=>`<button class="list-item ${state.questEnemyKey===key?'active':''}" data-enemy="${esc(key)}">${mode==='fixed'?'Slot '+esc(key):'候補 '+(Number(key)+1)} — Enemy ${esc(enemy.id)}<small>Drop: ${Object.keys(enemy.drop||{}).length}件 ${esc(questEnemySpritePath(enemy.id).split('/').pop()||'素材なし')}</small></button>`).join('')||'<div class="blank">敵がありません。</div>'}</div><div id="quest-enemy-editor"></div></div></div><div id="quest-findings">${findingsHTML(state.doc.findings||[])}</div>`;
 wireDocToolbar();$('[data-action=quest-clear-rewards]').onclick=openQuestClearRewards;$('[data-action=quest-status-index]').onclick=()=>openQuestStatusIndex();$('[data-action=quest-catalogs]').onclick=()=>attempt(openQuestCatalogs);$('[data-action=quest-bulk-drop]').onclick=()=>attempt(openQuestBulkDrop);$('#quest-wave').onchange=e=>{state.questWave=e.target.value;state.questEnemyKey=null;renderQuest()};
 const editWave=(action,mode)=>{
  try{
   const result=toolsPreview('quest.editor_wave_change',{document:state.doc.data,selected:state.questWave||'',action,mode});
   changeDoc(doc=>{Object.keys(doc).forEach(key=>delete doc[key]);Object.assign(doc,result.document)});
   state.questWave=result.selected;state.questEnemyKey=null;renderQuest();return true;
  }catch(error){notice(error.message,true);return false;}
 };
 $('[data-action=quest-add-wave]').onclick=()=>editWave('add');
 $('[data-action=quest-copy-wave]').onclick=()=>editWave('copy');
 for(const [action,delta] of [['quest-wave-up',-1],['quest-wave-down',1]]){
  const buttonNode=$(`[data-action=${action}]`);buttonNode.disabled=waves.indexOf(state.questWave)+delta<0||waves.indexOf(state.questWave)+delta>=waves.length;
  buttonNode.onclick=()=>editWave(delta<0?'up':'down');
 }
 $('[data-action=quest-delete-wave]').onclick=()=>askConfirm('Waveを削除',`${state.questWave}を削除します。`,()=>editWave('delete'));
 $('#quest-mode').onchange=e=>{const next=e.target.value;e.target.value=mode;askConfirm('配置方法を変更','配置方式を切り替えると、現在のWaveの敵設定が初期化されます。',()=>editWave('mode',next))};
 if(mode==='fixed'){$('#quest-grid').querySelectorAll('[data-quest-slot]').forEach(b=>b.onclick=()=>{const key=b.dataset.questSlot;const owner=occupied[key];if(owner!==undefined){state.questEnemyKey=owner;renderQuest();return}openQuestEnemySelection('fixed',key,true)})}
 else{
  $('#auto-min').onchange=e=>{changeDoc(doc=>doc[state.questWave].placement.min_count=int(e.target.value,1));renderQuest()};
  $('#auto-max').onchange=e=>{changeDoc(doc=>doc[state.questWave].placement.max_count=int(e.target.value,1));renderQuest()};
  $('[data-action=quest-add-candidate]').onclick=()=>openQuestEnemySelection('auto',null,true)}
 $('#quest-enemy-list').querySelectorAll('[data-enemy]').forEach(b=>b.onclick=()=>{state.questEnemyKey=b.dataset.enemy;renderQuest()});
 renderQuestEnemy(mode,enemies[state.questEnemyKey]);}
function questEnemySpritePath(enemyId){
 const entry=(state.questEnemies.entries||[]).find(item=>item.id===Number(enemyId));
 return entry?.path||'';
}
async function updateQuestSprite(enemyId){
 const image=$('#quest-sprite-preview'),path=questEnemySpritePath(enemyId);
 if(!image)return;
 if(!path){image.removeAttribute('src');image.hidden=true;return}
 try{
  const uri=await bridgeImage(`/api/quest/sprite?path=${encodeURIComponent(path)}&frame=0`);
  if(image.isConnected&&image.dataset.enemyId===String(enemyId)){
   image.src=uri;image.hidden=false;
  }
 }catch(error){
  if(image.isConnected&&image.dataset.enemyId===String(enemyId))image.hidden=true;
  notice('スプライトを表示できません: '+error.message,true);
 }
}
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
