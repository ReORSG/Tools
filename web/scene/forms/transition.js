'use strict';

function sceneTransitionFields(soundOptions){
 const {clock,writePreviewLayoutInput}=ScenePreviewRuntime;
 const MAX_SCENE_ROUTES=64;
 function transitionInspectorMarkup(transition){
  const mode=transition?.mode;
  const summary=mode==='normal'?`通常遷移：${esc(transition.scene)}`:mode==='conditional'?`条件付き遷移：${esc(transition.routes?.length||0)}件`:'未設定';
  const routes=mode==='conditional'&&Array.isArray(transition.routes)?`<ol class="scene-transition-summary">${transition.routes.map(r=>`<li>${esc(r.condition)} → ${esc(r.scene)}</li>`).join('')}</ol>`:'';
  return `<section class="scene-transition-inspector"><h3>シーン遷移</h3><p id="scene-transition-summary">${summary}</p>${routes}${button(mode?'シーン遷移を編集':'シーン遷移を登録','scene-transition','secondary mini')}</section>`;
 }
 function transitionInputMarkup(transition){
  const value=transition||{},mode=value.mode||'none';
  return `<section class="scene-transition-editor">
   <div class="field"><label for="scene-action-mode">シーン遷移</label><select id="scene-action-mode">${labeledOpt(['none','normal','conditional'],mode,{none:'なし（解除）',normal:'通常遷移',conditional:'条件付き遷移'})}</select></div>
   <div id="scene-transition-normal" ${mode==='normal'?'':'hidden'}>${field('scene-action-target','遷移先シーン名',value.scene||'','text','list="scene-transition-candidates" maxlength="128" autocomplete="off"')}</div>
   <div id="scene-transition-conditional" ${mode==='conditional'?'':'hidden'}><p class="muted">上から順に評価します。最初に成立した条件のシーンへ遷移します。条件名は英字と _ のみ（1〜128文字）です。</p><div id="scene-transition-routes"></div><div class="field-row"><button type="button" class="btn mini secondary" id="scene-transition-add">条件を追加</button><span id="scene-transition-count" role="status" class="muted"></span></div></div>
   <div id="scene-transition-picker" ${mode==='none'?'hidden':''}><datalist id="scene-transition-candidates"></datalist><div class="field-row"><div class="field"><label for="scene-transition-saved">保存済みシーン（候補）</label><select id="scene-transition-saved"><option value="">候補を読み込み中</option></select></div><div class="field" id="scene-transition-pick-row" hidden><label for="scene-transition-pick-target">入力対象</label><select id="scene-transition-pick-target"></select></div><button type="button" class="btn mini secondary" id="scene-transition-pick" disabled>遷移先へ入力</button><button type="button" class="btn mini ghost" id="scene-transition-refresh">再取得</button></div><p id="scene-transition-status" class="muted" role="status"></p><p class="muted">シーン名を直接入力することもできます。未作成の遷移先は後から作成してください。条件の判定はゲーム側で行います。</p></div>
   </section>`;
 }
 function attachTransitionEditor(host,transition){
  const mode=host.querySelector('#scene-action-mode'),normal=host.querySelector('#scene-action-target'),list=host.querySelector('#scene-transition-routes'),add=host.querySelector('#scene-transition-add'),count=host.querySelector('#scene-transition-count');
  const picker=host.querySelector('#scene-transition-saved'),pick=host.querySelector('#scene-transition-pick'),refresh=host.querySelector('#scene-transition-refresh'),status=host.querySelector('#scene-transition-status'),candidates=host.querySelector('#scene-transition-candidates');
  const pickTarget=host.querySelector('#scene-transition-pick-target'),pickRow=host.querySelector('#scene-transition-pick-row');
  let rows=Array.isArray(transition?.routes)?clone(transition.routes):[],activeIndex=0,request=0;
  const readRows=()=>Array.from(list.querySelectorAll('.scene-transition-route'),row=>({condition:row.querySelector('[data-condition]').value,scene:row.querySelector('[data-destination]').value}));
  const refreshPick=()=>{pick.disabled=!picker.value||mode.value==='none'||(mode.value==='conditional'&&!rows.length);};
  const drawRows=()=>{
   list.innerHTML=rows.map((r,i)=>`<div class="scene-transition-route"><div class="scene-transition-route-heading"><strong>条件 ${i+1}</strong><div class="field-row"><button type="button" class="btn mini ghost" data-route-move="${i},-1" ${i===0?'disabled':''} aria-label="条件 ${i+1} を上へ">↑</button><button type="button" class="btn mini ghost" data-route-move="${i},1" ${i===rows.length-1?'disabled':''} aria-label="条件 ${i+1} を下へ">↓</button><button type="button" class="btn mini ghost" data-route-remove="${i}" aria-label="条件 ${i+1} を削除">削除</button></div></div><div class="scene-transition-route-fields"><div class="field"><label for="scene-condition-${i}">条件名</label><input id="scene-condition-${i}" data-condition value="${esc(r.condition)}" maxlength="128" autocomplete="off"></div><div class="field"><label for="scene-destination-${i}">遷移先シーン名</label><input id="scene-destination-${i}" data-destination value="${esc(r.scene)}" list="scene-transition-candidates" maxlength="128" autocomplete="off"></div></div></div>`).join('');
   activeIndex=Math.max(0,Math.min(activeIndex,rows.length-1));
   pickTarget.replaceChildren(...rows.map((_,i)=>new Option(`条件 ${i+1}`,String(i))));pickTarget.value=String(activeIndex);
   list.querySelectorAll('[data-destination]').forEach((input,i)=>input.onfocus=()=>{activeIndex=i;pickTarget.value=String(i);refreshPick();});
   list.querySelectorAll('[data-route-remove]').forEach(b=>b.onclick=()=>{rows=readRows();rows.splice(Number(b.dataset.routeRemove),1);drawRows();});
   list.querySelectorAll('[data-route-move]').forEach(b=>b.onclick=()=>{rows=readRows();const [i,delta]=b.dataset.routeMove.split(',').map(Number),j=i+delta;if(j<0||j>=rows.length)return;rows.splice(j,0,rows.splice(i,1)[0]);activeIndex=j;drawRows();list.querySelectorAll('[data-destination]')[j]?.focus();});
   add.disabled=rows.length>=MAX_SCENE_ROUTES;count.textContent=`${rows.length} / ${MAX_SCENE_ROUTES}件`;refreshPick();
  };
  add.onclick=()=>{rows=readRows();if(rows.length>=MAX_SCENE_ROUTES)return;rows.push({condition:'',scene:''});activeIndex=rows.length-1;drawRows();list.querySelectorAll('[data-condition]')[activeIndex]?.focus();};
  const syncMode=()=>{const conditional=mode.value==='conditional';pickRow.hidden=!conditional;host.querySelector('#scene-transition-normal').hidden=mode.value!=='normal';host.querySelector('#scene-transition-conditional').hidden=!conditional;host.querySelector('#scene-transition-picker').hidden=mode.value==='none';if(conditional&&!rows.length){rows=[{condition:'',scene:''}];drawRows();}refreshPick();};
  mode.onchange=syncMode;picker.onchange=refreshPick;pickTarget.onchange=()=>{activeIndex=Number(pickTarget.value);refreshPick();};
  pick.onclick=()=>{if(!picker.value)return;const input=mode.value==='normal'?normal:mode.value==='conditional'?list.querySelectorAll('[data-destination]')[activeIndex]:null;if(input){input.value=picker.value;input.focus();}};
  // Candidate listing is advisory, not a requirement for authoring forward references.
  const loadCandidates=async()=>{
   const token=++request;refresh.disabled=true;status.textContent='保存済みシーンを取得中…';
   try{
    const result=await api('/api/files?kind=scene');
    if(!picker.isConnected||token!==request)return;
    const names=[...new Set((result.files||[]).map(f=>/^out\/scene\/([^/]+)\.json$/.exec(f.path)?.[1]).filter(validSceneFilename))].sort();
    const previous=picker.value;picker.replaceChildren(new Option('（選択してください）',''),...names.map(n=>new Option(n,n)));if(names.includes(previous))picker.value=previous;
    candidates.replaceChildren(...names.map(n=>new Option(n,n)));status.textContent=`保存済み候補 ${names.length}件。条件付き遷移では入力対象を指定できます。`;
   }catch(error){if(picker.isConnected&&token===request)status.textContent='候補を取得できませんでした。シーン名の直接入力または再取得が可能です。';}
   finally{if(picker.isConnected&&token===request){refresh.disabled=false;refreshPick();}}
  };
  refresh.onclick=()=>void loadCandidates();drawRows();syncMode();void loadCandidates();
 }
 function readTransition(host){
  const mode=host.querySelector('#scene-action-mode').value;
  if(mode==='none')return null;
  let transition;
  if(mode==='normal'){
   transition={mode,scene:host.querySelector('#scene-action-target').value.trim()};
  }else if(mode==='conditional'){
   transition={mode,routes:[...host.querySelectorAll('.scene-transition-route')].map(row=>({
    condition:row.querySelector('[data-condition]').value.trim(),scene:row.querySelector('[data-destination]').value.trim()
   }))};
  }else throw Error('遷移方式を確認してください。');
  const core=clock();
  writePreviewLayoutInput(core,JSON.stringify(transition));
  const issue=core.preview_transition_validate(),row=core.preview_transition_issue_row();
  if(issue===4)throw Error(`条件付き遷移は1〜${MAX_SCENE_ROUTES}件指定してください。`);
  if(issue===3&&row<0)throw Error(`条件 ${-row}：条件名が重複しています。`);
  if(issue===3&&row>0)throw Error(`条件 ${row}：条件名は英字と _ のみ（1〜128文字）で指定してください。`);
  if(issue===2&&row>0)throw Error(`条件 ${row}：遷移先シーン名を確認してください。`);
  if(issue===2&&mode==='normal')throw Error(`遷移先シーン名は${SCENE_NAME_FORMAT}で指定してください。`);
  if(issue)throw Error('シーン遷移を検証できませんでした。');
  if(mode==='normal'&&SCENE_RESERVED.test(transition.scene))throw Error(`遷移先シーン名は${SCENE_NAME_FORMAT}で指定してください。`);
  if(mode==='conditional'){
   const reserved=transition.routes.findIndex(route=>SCENE_RESERVED.test(route.scene));
   if(reserved>=0)throw Error(`条件 ${reserved+1}：遷移先シーン名を確認してください。`);
  }
  return transition;
 }
 function actionInputMarkup(se,transition){
  return `<div class="field"><label for="scene-action-se">SE（登録名）</label><select id="scene-action-se">${soundOptions(se||'')}</select></div>${transitionInputMarkup(transition)}`;
 }
 function readAction(host){
  const se=host.querySelector('#scene-action-se').value,transition=readTransition(host);
  if(se&&!Object.hasOwn(state.doc.data.assets?.se||{},se))throw Error('SEを先に「音声素材」へ登録してください。');
  return {se,transition};
 }
 return {transitionInspectorMarkup,transitionInputMarkup,attachTransitionEditor,
  readTransition,actionInputMarkup,readAction};
}
