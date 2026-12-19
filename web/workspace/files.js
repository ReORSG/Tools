'use strict';
async function readFiles(kind){
 const epoch=routeEpoch;
 if(kind==='quest'){
  const index=await api('/api/quest/index');
  if(epoch===routeEpoch){state.questIndex=index;state.files=index.items;}
  return index.items;
 }
 const data=await api(`/api/files?kind=${encodeURIComponent(kind)}`);
 if(epoch===routeEpoch&&['scene','viewer'].includes(kind))state.files=data.files;
 return data.files;
}

function renderExplorer(kind){explorerLimit=EXPLORER_BATCH_SIZE;state.files=[];if(kind==='atlas'){state.atlas=null;state.viewerFolder=null;}if(kind==='quest')state.questIndex=null;const description={atlas:'plist/ExportJsonを一覧から選択し、アトラスの構造とスプライトを確認します。',quest:'QuestのWave・敵・Dropを編集します。保存前に既存のQuest検証を実行します。',scene:'Scene v2のUI配置をプレビューし、位置・倍率・回転を調整します。'}[kind];view.innerHTML='<section class="editor-screen">'+titleBar(TITLES[kind],'',kind==='quest'?button('新規クエスト','new-quest')+button('ID指定で新規','new-quest-id','secondary')+button('ランダム生成','quest-random','secondary')+button('プリセット管理','quest-random-presets','ghost')+button('サンプル','demo-quest','ghost'):kind==='scene'?button('新規シーン','new-scene'):'')+`<div class="split tool-split"><div class="panel file-panel"><div class="panel-heading"><h2>ファイル</h2>${button('更新','refresh-files','ghost mini')}</div><div class="ux-file-search"><input class="filter-input" id="file-filter" placeholder="名前・パスで絞り込む" aria-label="ファイル検索"><button type="button" id="file-filter-clear" class="btn ghost mini" aria-label="ファイル検索を解除" disabled>解除</button></div><div id="file-count" class="muted ux-file-count" role="status">読み込み中</div><div id="file-list" class="select-list" aria-label="ファイル一覧"><div class="blank">ファイル一覧を読み込み中です。</div></div></div><div id="editor" class="panel"><div class="blank">ファイルを選択してください。</div></div></div></section>`;
  $('[data-action=refresh-files]').onclick=()=>attempt(async()=>{const control=$('[data-action=refresh-files]');if(control.disabled)return;control.disabled=true;try{await reloadFileList(kind);if(control.isConnected)notice('ファイル一覧を更新しました。');}finally{if(control.isConnected)control.disabled=false;}});
 const filter=$('#file-filter'),clear=$('#file-filter-clear'),list=$('#file-list');
 filter.oninput=()=>{clear.disabled=!filter.value;explorerLimit=EXPLORER_BATCH_SIZE;drawFileList(kind);list.scrollTop=0;};
 clear.onclick=()=>{filter.value='';filter.oninput();filter.focus();};
 filter.onkeydown=e=>{if(e.isComposing)return;if(e.key==='ArrowDown'){const first=list.querySelector('[data-file],[data-folder]');if(first){e.preventDefault();first.focus();}}else if(e.key==='Escape'&&filter.value){e.preventDefault();clear.click();}};
 list.onkeydown=e=>{if(e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;const rows=[...list.querySelectorAll('[data-file],[data-folder]')],index=rows.indexOf(e.target);if(index<0)return;const next=e.key==='Home'?0:e.key==='End'?rows.length-1:e.key==='ArrowUp'?index-1:e.key==='ArrowDown'?index+1:null;if(next===null)return;e.preventDefault();const target=next<0?filter:rows[Math.min(next,rows.length-1)];target?.focus();};
 if(kind==='quest'){
  const epoch=routeEpoch;
  attempt(async()=>{
   const [items,enemies,speeds]=await Promise.all([
    api('/api/quest/item-master'),api('/api/quest/enemies'),api('/api/quest/speed-codes')]);
   if(!currentRoute(epoch,'quest'))return;
   state.questItemMaster=items;state.questEnemies=enemies;state.questSpeedCodes=speeds;
   if(state.doc){const focus=document.activeElement;if(!focus?.closest('#editor input,#editor textarea,#editor select'))renderQuest();}
  });
  const openRandom=(management,trigger)=>attempt(async()=>{
   const epoch=routeEpoch;
   // One launch at a time; do not replace an already open dialog when a request finishes.
   await lockScreen(async()=>{
    const [speeds,enemies]=await Promise.all([state.questSpeedCodes?.found?state.questSpeedCodes:api('/api/quest/speed-codes'),state.questEnemies?.found?state.questEnemies:api('/api/quest/enemies')]);
    if(!currentRoute(epoch,'quest')||$('#modal-host .dialog'))return;state.questSpeedCodes=speeds;state.questEnemies=enemies;openQuestRandomGenerator(management);$('#modal-host').returnFocus=trigger;
   });
  });
  $('[data-action=quest-random]').onclick=event=>openRandom(false,event.currentTarget);
  $('[data-action=quest-random-presets]').onclick=event=>openRandom(true,event.currentTarget);
  const createQuest=demo=>attempt(()=>replaceDocument('quest',async()=>{
   const index=await api('/api/quest/index');
   if(index.next_id===null)throw Error('クエストIDが上限に達しています。');
   const payload=demo?await api('/api/demo/quest'):{data:{clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'fixed',slots:{}}}},findings:[]};
   return {index,payload:{...payload,path:`out/quest/${index.next_id}.json`,sha256:null}};
  },({index,payload})=>{state.questIndex=index;setDocument('quest',payload);state.dirty=true;renderQuest();drawQuestFiles();},'現在の未保存の編集内容を破棄して新規作成しますか？'));
  $('[data-action=new-quest]').onclick=()=>createQuest(false);
  $('[data-action=new-quest-id]').onclick=()=>attempt(()=>replaceDocument('quest',()=>api('/api/quest/index'),index=>{
   modal('QuestIDを指定して新規作成',`<p>実データで確定したQuestID（ストーリーの場合はsid）を指定します。章番号や話数からIDを推測しません。</p>${field('new-quest-id-value','QuestID（0～4294967295）','','text','inputmode="numeric" autofocus')}`,host=>{
    const text=$('#new-quest-id-value',host).value;
    if(!/^(0|[1-9][0-9]{0,9})$/.test(text)||Number(text)>4294967295)throw Error('正規10進表記のu32整数が必要です。');
    if(index.items.some(item=>item.id===Number(text)))throw Error('同じQuestIDが存在します。既存Questを編集してください。');
    state.questIndex=index;setDocument('quest',{data:{clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'fixed',slots:{}}}},path:`out/quest/${text}.json`,sha256:null,findings:[]});state.dirty=true;renderQuest();drawQuestFiles();return true;
   },'新規作成');
  },'現在の未保存の編集内容を破棄して新規作成しますか？'));

  $('[data-action=demo-quest]').onclick=()=>createQuest(true);
 }
 if(kind==='scene')$('[data-action=new-scene]').onclick=()=>attempt(async()=>{
  await replaceDocument('scene',async()=>(await api('/api/files?kind=scene')).files,files=>modal('新規シーン',field('new-scene-name','シーン名（同名のJSONファイルとして保存）',''),host=>{
   const name=$('#new-scene-name',host).value.trim();
   if(!validSceneFilename(name)){notice(`シーン名は${SCENE_NAME_FORMAT}で指定してください。`,true);return false;}
   const path=sceneFilePath(name);
   if(files.some(f=>f.path.toLowerCase()===path.toLowerCase())){notice('同名のシーンファイルが存在します。',true);return false;}
   setDocument('scene',{data:{version:2,scene:name,assets:{background:{},bgm:{},se:{},ui:{image:{},button:{},'toggle button':{},window:{}},animation:{}},asset_order:[],critical:[],prefetch:[]},path,sha256:null,findings:[]});
   state.dirty=true;renderScene();drawFileList('scene');return true;
  },'作成'),'現在の未保存の編集内容を破棄して新規作成しますか？');
 });
 attempt(()=>reloadFileList(kind));}
async function loadViewerFolder(path){
 const epoch=routeEpoch;
 const folder=await api(`/api/viewer/folder?directory=${encodeURIComponent(path)}`);
 if(!currentRoute(epoch,'atlas')||state.viewerDirectory!==path)return; // A newer folder selection supersedes this response.
 state.viewerFolder=folder;
 if(state.route==='atlas'&&$('#file-list'))drawFileList('atlas');
}
async function reloadFileList(kind){
 const epoch=routeEpoch, list=$('#file-list'), count=$('#file-count');
 if(list)list.setAttribute('aria-busy','true');
 if(count)count.textContent='読み込み中…';
 try{
  if(kind==='atlas'){
   const path=state.viewerDirectory||'assets';
   await Promise.all([readFiles('viewer'),loadViewerFolder(path)]);
  }else await readFiles(kind);
  if(currentRoute(epoch,kind))drawFileList(kind);
 }catch(error){
  if(currentRoute(epoch,kind)&&count){count.textContent='読み込み失敗 — 更新で再試行';if(!list.querySelector('[data-file],[data-folder]'))list.innerHTML='<div class="blank">一覧を読み込めませんでした。「更新」で再試行できます。</div>';}
  throw error;
 }finally{list?.removeAttribute('aria-busy');}
}
function setExplorerCount(total,visible=total,folders=0){
 const count=$('#file-count');if(count)count.textContent=`${visible} / ${total}件${folders?`・フォルダー ${folders}件`:''}`;
}
function drawFileList(kind){
 const list=$('#file-list');if(!list)return;const top=list.scrollTop;
 const focused=document.activeElement,attribute=list.contains(focused)?['data-file','data-folder','data-quest-title','data-quest-move'].find(key=>focused.hasAttribute(key)):null;
 const value=attribute?focused.getAttribute(attribute):null,delta=focused?.getAttribute('data-delta');
 try{drawFileListContent(kind);}finally{list.scrollTop=top;}
 if(attribute){const replacement=[...list.querySelectorAll(`[${attribute}]`)].find(row=>row.getAttribute(attribute)===value&&row.getAttribute('data-delta')===delta);replacement?.focus({preventScroll:true});}
}
function explorerMore(list,kind,total){
 if(total<=explorerLimit)return;
 list.insertAdjacentHTML('beforeend',`<div class="explorer-more"><span>${explorerLimit} / ${total}件</span>${button('さらに表示','explorer-more','secondary mini')}</div>`);
 list.querySelector('[data-action=explorer-more]').onclick=()=>{explorerLimit+=EXPLORER_BATCH_SIZE;drawFileList(kind);};
}
function drawFileListContent(kind){if(kind==='quest'){drawQuestFiles();return}
 if(kind==='atlas'){
  const path=state.viewerDirectory||'assets';
  const all=state.files.filter(f=>f.path.startsWith('assets/'));
  const query=($('#file-filter')?.value||'').trim().toLowerCase();
  const folder=state.viewerFolder?.directory===path?state.viewerFolder:null;
  const matching=query?all.filter(f=>f.path.toLowerCase().includes(query)):(folder?.files||[]);
  const directories=query?[]:(folder?.directories||[]).map(d=>d.path);
  const current=path.split('/').slice(1).join('/')||'assets';
  const parent=path==='assets'?'assets':path.split('/').slice(0,-1).join('/');
  $('#file-list').innerHTML=`<div class="viewer-directory"><strong title="${esc(path)}">${esc(current)}</strong>${path!=='assets'?'<button class="btn mini ghost" data-folder="'+esc(parent)+'">上の階層へ</button>':''}</div>`+
   directories.map(d=>`<button class="list-item viewer-folder" data-folder="${esc(d)}" title="${esc(d)}">▸ ${esc(d.split('/').pop())}<small>フォルダー</small></button>`).join('')+
   matching.slice(0,explorerLimit).map(f=>`<button class="list-item ${state.atlas?.path===f.path?'active':''}" aria-pressed="${state.atlas?.path===f.path}" data-file="${esc(f.path)}" title="${esc(f.path)}">${esc(f.path.split('/').pop())}<small class="small-path">${esc(f.path)}${typeof f.size==='number'?' · '+(f.size/1024).toFixed(1)+' KB':''}</small></button>`).join('')+
   (!folder&&!query?'<div class="blank">フォルダーを読み込み中です。</div>':!directories.length&&!matching.length?'<div class="blank">このフォルダーに対象ファイルはありません。</div>':'');
  setExplorerCount(matching.length,Math.min(explorerLimit,matching.length),directories.length);
  explorerMore($('#file-list'),kind,matching.length);
  $('#file-list').querySelectorAll('[data-folder]').forEach(b=>b.onclick=()=>attempt(async()=>{
   state.viewerDirectory=b.dataset.folder;state.viewerFolder=null;explorerLimit=EXPLORER_BATCH_SIZE;drawFileList(kind);$('#file-list').scrollTop=0;
   await loadViewerFolder(state.viewerDirectory);
  }));
  $('#file-list').querySelectorAll('[data-file]').forEach(b=>b.onclick=()=>attempt(async()=>{
   await openExplorerFile('atlas',b.dataset.file);
  }));
  return;
 }
const filter=($('#file-filter')?.value||'').toLowerCase();const found=state.files.filter(f=>f.path.toLowerCase().includes(filter));$('#file-list').innerHTML=found.length?found.slice(0,explorerLimit).map(f=>`<button class="list-item ${state.docType===kind&&state.doc?.path===f.path?'active':''}" aria-pressed="${state.docType===kind&&state.doc?.path===f.path}" data-file="${esc(f.path)}" title="${esc(f.path)}">${esc(f.path.split('/').pop())}<small class="small-path">${esc(f.path)} · ${(f.size/1024).toFixed(1)} KB</small></button>`).join(''):'<div class="blank">対象ファイルがありません。</div>';
 setExplorerCount(found.length,Math.min(explorerLimit,found.length));
 explorerMore($('#file-list'),kind,found.length);
 $('#file-list').querySelectorAll('[data-file]').forEach(b=>b.onclick=()=>attempt(async()=>{
 await openExplorerFile(kind,b.dataset.file);
 }));}
async function openExplorerFile(kind,path){
 if(kind==='atlas'){
  return replaceDocument(kind,()=>api('/api/atlas/open',{path}),result=>{state.atlas=result;state.atlas.path=path;state.atlasName='';renderAtlas();drawFileList(kind);});
 }
 if(state.dirty&&state.docType===kind&&state.doc?.path===path)return;
 return replaceDocument(kind,()=>api('/api/document/open',{tool:kind,path}),async result=>{
  setDocument(kind,result);rerenderDoc();drawFileList(kind);await offerDraftRecovery(kind,path);
 });
}
