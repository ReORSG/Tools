'use strict';

function createSceneAudioDialog({
 audio,root,validateAssetName,mutate,readEntries,preserveSceneRegistryOrder,sceneEditProjection,
}){
 const {stopSceneAudio,updateAudioControls,audioPreviewUri}=audio;
 const AUDIO_PAGE_SIZE=50;
 // Incomplete drafts may still contain objects outside the typed Scene schema.
 function updateDraftEffects(assets,previous,replacement){
  function visit(record){
   if(!record||typeof record!=='object')return;
   if(!Array.isArray(record)&&Object.hasOwn(record,'se')&&record.se===previous){
    if(replacement===null)delete record.se;
    else record.se=replacement;
   }
   for(const child of Object.values(record))if(child&&typeof child==='object')visit(child);
  }
  visit(assets.ui);visit(assets.animation);visit(assets.background);
 }
 function renameSceneAudio(d,type,oldName,newName){
  if(!['se','bgm'].includes(type)||!Object.hasOwn(d.assets?.[type]||{},oldName))throw Error('音声が見つかりません。');
  if(!validateAssetName(newName))throw Error('音声名の形式を確認してください。');
  if(newName===oldName)return false;
  if(Object.hasOwn(d.assets[type],newName))throw Error('同名の音声が登録されています。');
  d.assets[type]=Object.fromEntries(Object.entries(d.assets[type]).map(([key,value])=>[key===oldName?newName:key,value]));
  const before=type+'.'+oldName,after=type+'.'+newName;
  for(const key of ['critical','prefetch','asset_order'])if(Array.isArray(d[key]))d[key]=d[key].map(ref=>ref===before?after:ref);
  if(type==='se')updateDraftEffects(d.assets,oldName,newName);
  return true;
 }
 function removeSceneAudio(d,type,name){
  delete d.assets[type][name];
  const ref=type+'.'+name;
  for(const key of ['critical','prefetch','asset_order'])if(Array.isArray(d[key]))d[key]=d[key].filter(v=>v!==ref);
  if(type==='se')updateDraftEffects(d.assets,name,null);
 }
 async function editSceneAudioRegistration(doc,type,name,destination){
  if(doc.version===2){
   const next=clone(doc);
   next.asset_order=readEntries(next).map(entry=>entry.ref);
   const source=type+'.'+name;
   const updated=destination===null
    ?await api('/api/scene/delete-assets',{document:next,selected:[source],initial_choices:{}},{quiet:true})
    :await api('/api/scene/rename-asset',{document:next,source,name:destination},{quiet:true});
   if(updated)return preserveSceneRegistryOrder(doc,updated,{kind:type,previous:name,replacement:destination});
  }
  const draft=clone(doc);
  if(destination===null)removeSceneAudio(draft,type,name);
  else renameSceneAudio(draft,type,name,destination);
  return draft;
 }
 async function editSceneAudio(initialType='bgm',initialName=''){
  const doc=state.doc;
  if(!doc||state.route!=='scene')return;
  stopSceneAudio();
  let type=initialType==='se'?'se':'bgm',selectedName=null,draftFile='',files=[],fileSet=new Set(),page=0,scan=0,loading=true,scanReady=false,request=0;
  const existing=()=>doc.data.assets?.[type]||{};
  const asPath=value=>typeof value==='string'?value.replace(/^\.\//,''):'';
  modal('BGM / SE 管理',`<p class="muted scene-audio-help">登録名を選択して音源を差し替えられます。変更を反映した後、シーンの「保存」でJSONに保存します。</p>
   <div class="scene-audio-workspace">
    <section class="scene-audio-registered"><div class="scene-audio-tabs" role="group" aria-label="音声の種類"><button id="scene-audio-bgm" class="btn secondary" type="button">BGM</button><button id="scene-audio-se" class="btn secondary" type="button">SE</button></div>
     <div class="scene-audio-list-tools"><strong id="scene-audio-registered-count"></strong><button class="btn mini secondary" id="scene-audio-new" type="button">新規追加</button></div>
     <input id="scene-audio-registered-filter" aria-label="登録音声を検索" placeholder="登録名・音源で検索">
     <div id="scene-audio-registered-list" class="scene-audio-registered-list"></div>
    </section>
    <section class="scene-audio-edit"><div class="scene-audio-edit-scroll"><div class="scene-audio-edit-head"><strong id="scene-audio-edit-title"></strong><button id="scene-audio-delete" class="btn mini danger" type="button">登録を削除</button></div>
     ${field('audio-name','登録名','')}
     <div class="scene-audio-current"><div class="muted">登録済みの音源</div><div id="scene-audio-original" class="scene-audio-path"></div><small id="scene-audio-missing" class="muted" hidden>音源が見つかりません。差し替えてください。</small></div>
     <div class="scene-checks"><label><input id="scene-audio-critical" type="checkbox"> 必須読み込み</label><label><input id="scene-audio-prefetch" type="checkbox"> 先読み</label></div>
     <div class="scene-audio-list-tools"><strong>音源を選択</strong><button id="scene-audio-refresh" class="btn mini ghost" type="button">再検索</button></div>
     <input id="audio-filter" aria-label="音源を検索" placeholder="ファイル名・パス・拡張子で検索">
     <div class="scene-audio-pagination"><button id="scene-audio-prev" class="btn mini ghost" type="button">前へ</button><span id="audio-file-count" class="muted" role="status"></span><button id="scene-audio-next" class="btn mini ghost" type="button">次へ</button></div>
     <select id="audio-file" aria-label="音源ファイル一覧" size="6"></select></div>
     <div class="scene-audio-edit-footer"><div class="scene-audio-current"><div class="muted">選択した音源（反映前）</div><div id="scene-audio-candidate" class="scene-audio-path"></div></div>
     <div class="scene-audio-edit-actions"><button id="scene-audio-preview-current" class="btn mini ghost" type="button">登録済みを試聴</button><button id="scene-audio-preview-candidate" class="btn mini secondary" type="button">選択音源を試聴</button><button id="scene-audio-apply" class="btn" type="button">変更を反映</button></div></div>
    </section>
   </div>
   <div class="scene-audio-player"><audio id="scene-audio-player" controls preload="none" aria-label="音声試聴プレーヤー"></audio><button class="btn mini ghost" type="button" id="scene-audio-stop">停止</button><label class="scene-hca-consent"><input id="scene-hca-allow" type="checkbox" ${audio.hcaAllowed?'checked':''}> HCA試聴を許可（外部デコーダー）</label><span id="scene-audio-status" role="status">試聴する音源を選択してください。</span></div>`,null,'閉じる');
  const dialog=$('#modal-host .dialog');dialog.classList.add('scene-audio-dialog');
  const get=id=>dialog.querySelector('#'+id),player=get('scene-audio-player'),status=get('scene-audio-status'),nameInput=get('audio-name'),sourceList=get('audio-file'),registered=get('scene-audio-registered-list'),sourceFilter=get('audio-filter');
  const active=()=>dialog.isConnected&&state.route==='scene'&&state.doc===doc;
  const original=()=>selectedName!==null&&Object.hasOwn(existing(),selectedName)?existing()[selectedName]:null;
  const originalPath=()=>asPath(original()?.file);
  const flag=(key)=>selectedName!==null&&(doc.data[key]||[]).includes(type+'.'+selectedName);
  const changed=()=>selectedName===null?!!(nameInput.value||draftFile||get('scene-audio-critical').checked||get('scene-audio-prefetch').checked):nameInput.value!==selectedName||draftFile!==originalPath()||get('scene-audio-critical').checked!==flag('critical')||get('scene-audio-prefetch').checked!==flag('prefetch');
  const canLeave=()=>!changed()||confirm('まだ反映していない音声設定を破棄しますか？');
  const stopTrial=(message='停止しました。')=>{request++;player.pause();player.removeAttribute('src');player.load();status.textContent=message;};
  // The common dialog host is permanent. Check the actual dialog node and
  // invalidate pending loads when it is closed or replaced.
  const observer=new MutationObserver(()=>{if(!dialog.isConnected){stopTrial();observer.disconnect();}});
  observer.observe($('#modal-host'),{childList:true,subtree:true});
  const close=dialog.querySelector('[data-action=submit]');close.onclick=()=>{if(canLeave()){stopTrial();observer.disconnect();closeDialog();}};
  const refreshActions=()=>{
   const hasOriginal=!!originalPath(),hasCandidate=!!draftFile;
   get('scene-audio-missing').hidden=loading||!scanReady||!hasOriginal||fileSet.has(originalPath());
   get('scene-audio-preview-current').disabled=!hasOriginal;
   get('scene-audio-preview-candidate').disabled=!hasCandidate;
   get('scene-audio-delete').disabled=selectedName===null;
   get('scene-audio-apply').disabled=!changed()||!nameInput.value.trim()||!hasCandidate||(draftFile!==originalPath()&&!fileSet.has(draftFile));
   get('scene-audio-apply').textContent=selectedName===null?'登録':draftFile!==originalPath()?'音源を差し替え':'変更を反映';
   get('scene-audio-candidate').textContent=draftFile||'未選択';
   get('scene-audio-candidate').title=draftFile;
  };
  const drawRegistered=()=>{
   const records=existing(),names=Object.keys(records),query=get('scene-audio-registered-filter').value.trim().toLowerCase();
   get('scene-audio-bgm').textContent=`BGM (${Object.keys(doc.data.assets?.bgm||{}).length})`;
   get('scene-audio-se').textContent=`SE (${Object.keys(doc.data.assets?.se||{}).length})`;
   for(const kind of ['bgm','se']){const b=get('scene-audio-'+kind);b.setAttribute('aria-pressed',String(kind===type));b.classList.toggle('secondary',kind!==type);}
   get('scene-audio-registered-count').textContent=`${type.toUpperCase()} 登録済み ${names.length}件`;
   const shown=names.filter(name=>(name+' '+asPath(records[name]?.file)).toLowerCase().includes(query));
   const scroll=registered.scrollTop;
   registered.innerHTML=shown.map(name=>`<button type="button" class="scene-audio-registered-row ${name===selectedName?'active':''}" aria-pressed="${name===selectedName}" data-audio-name="${esc(name)}"><strong>${esc(name)}</strong><small title="${esc(asPath(records[name]?.file))}">${esc(asPath(records[name]?.file)||'音源未設定')}</small></button>`).join('')||'<p class="muted">該当する登録音声がありません。</p>';
   registered.scrollTop=scroll;
  };
  const filteredFiles=()=>searchRows(files,sourceFilter.value,file=>file.path);
  const drawFiles=()=>{
   const filtered=filteredFiles(),pages=Math.max(1,Math.ceil(filtered.length/AUDIO_PAGE_SIZE));page=Math.min(Math.max(0,page),pages-1);
   const first=page*AUDIO_PAGE_SIZE;
   sourceList.replaceChildren(...filtered.slice(first,first+AUDIO_PAGE_SIZE).map(file=>new Option(file.path,file.path)));
   sourceList.value=draftFile;
   if(sourceList.value!==draftFile)sourceList.selectedIndex=-1;
   get('audio-file-count').textContent=loading?'音源を検索中…':filtered.length?`${first+1}～${Math.min(first+AUDIO_PAGE_SIZE,filtered.length)} / ${filtered.length}件`:'0件';
   get('scene-audio-prev').disabled=loading||page===0;get('scene-audio-next').disabled=loading||page+1>=pages;
   sourceList.disabled=loading||!filtered.length;
   refreshActions();
  };
  function selectRegistration(name){
   selectedName=name;
   draftFile=originalPath();nameInput.value=name??'';
   get('scene-audio-edit-title').textContent=name===null?`${type.toUpperCase()} 新規登録`:`${type.toUpperCase()} / ${name}`;
   get('scene-audio-original').textContent=draftFile||'未登録';
   get('scene-audio-original').title=draftFile;
   get('scene-audio-critical').checked=flag('critical');get('scene-audio-prefetch').checked=flag('prefetch');
   // Reveal the current file without changing its value when filtering.
   sourceFilter.value='';const index=files.findIndex(file=>file.path===draftFile);page=index<0?0:Math.floor(index/AUDIO_PAGE_SIZE);
   stopTrial('試聴する音源を選択してください。');drawRegistered();drawFiles();
  }
  async function refreshFiles(){
   const generation=++scan;audio.clearCache();loading=true;get('scene-audio-refresh').disabled=true;drawFiles();
   try{
    const result=await api('/api/files?kind=audio',undefined,{quiet:true});
    if(!active()||generation!==scan)return;
    files=result.files.filter(f=>typeof f.path==='string'&&f.path.startsWith(root)&&/\.(wav|mp3|ogg|hca)$/i.test(f.path));fileSet=new Set(files.map(f=>f.path));scanReady=true;
    const index=filteredFiles().findIndex(file=>file.path===draftFile);if(index>=0)page=Math.floor(index/AUDIO_PAGE_SIZE);
    status.textContent=`音源 ${files.length}件を取得しました。`+(originalPath()&&!fileSet.has(originalPath())?' 登録済み音源が見つかりません。差し替えできます。':'');
   }catch(error){if(active()&&generation===scan)status.textContent='音源一覧を取得できません：'+error.message;}
   finally{if(active()&&generation===scan){loading=false;get('scene-audio-refresh').disabled=false;drawFiles();}}
  }
  async function trial(source,label){
   if(!source)return;
   stopTrial(label+' を読み込み中…');const generation=request;
   try{
    const uri=await audioPreviewUri(source);
    if(!active()||generation!==request)return;
    player.src=uri;player.loop=type==='bgm';player.volume=audio.volume(type);player.load();
    status.textContent=label;
    try{await player.play();}catch(error){if(active()&&generation===request)status.textContent=label+' — 再生できない場合は音源形式を確認してください。';}
   }catch(error){if(active()&&generation===request)status.textContent='試聴できません：'+error.message;}
  }
  player.addEventListener('error',()=>{if(active()&&player.hasAttribute('src'))status.textContent='音声の再生に失敗しました。音源形式を確認してください。';});
  for(const kind of ['bgm','se'])get('scene-audio-'+kind).onclick=()=>{if(kind===type||!canLeave())return;type=kind;get('scene-audio-registered-filter').value='';selectRegistration(Object.keys(existing())[0]??null);};
  registered.onclick=event=>{const row=event.target.closest('[data-audio-name]');if(row&&row.dataset.audioName!==selectedName&&canLeave())selectRegistration(row.dataset.audioName);};
  get('scene-audio-registered-filter').oninput=drawRegistered;
  get('scene-audio-new').onclick=()=>{if(!canLeave())return;selectRegistration(null);nameInput.focus();};
  get('scene-audio-refresh').onclick=refreshFiles;
  sourceFilter.oninput=()=>{page=0;drawFiles();};
  get('scene-audio-prev').onclick=()=>{page--;drawFiles();};get('scene-audio-next').onclick=()=>{page++;drawFiles();};
  sourceList.onchange=()=>{if(!sourceList.value)return;draftFile=sourceList.value;stopTrial('選択音源を試聴できます。');
   if(selectedName===null&&!nameInput.value){const stem=draftFile.split('/').at(-1).replace(/\.[^.]+$/,'').replace(/[^\p{L}\p{N}_.-]/gu,'_').slice(0,100)||type;let name=stem,n=2;while(Object.hasOwn(existing(),name))name=stem+'_'+n++;nameInput.value=name;}
   refreshActions();};
  sourceList.ondblclick=()=>{if(sourceList.value)trial(draftFile,draftFile);};
  for(const id of ['audio-name','scene-audio-critical','scene-audio-prefetch'])get(id).oninput=refreshActions;
  get('scene-audio-preview-current').onclick=()=>trial(originalPath(),type+'.'+selectedName);
  get('scene-audio-preview-candidate').onclick=()=>trial(draftFile,draftFile);
  get('scene-audio-stop').onclick=()=>stopTrial();
  get('scene-hca-allow').onchange=event=>{
   if(event.target.checked&&!audio.hcaAllowed&&!confirm('アプリ直下のvgmstream-win64/vgmstream-cli.exeを使うHCA変換を許可しますか？')){event.target.checked=false;return;}
   audio.setHcaPermission(event.target.checked);stopTrial();stopSceneAudio();
  };
  get('scene-audio-apply').onclick=()=>attempt(async()=>{
   if(!active())return;
   const name=nameInput.value.trim(),oldName=selectedName,file=draftFile,oldPath=originalPath();
   if(!validateAssetName(name))throw Error('登録名は1～128文字の英数字・_・-・.を指定してください。');
   if(name!==oldName&&Object.hasOwn(existing(),name))throw Error('同名の音声が登録されています。');
   if(!file||((oldName===null||file!==oldPath)&&!fileSet.has(file)))throw Error('一覧から音源を選択してください。');
   const critical=get('scene-audio-critical').checked,prefetch=get('scene-audio-prefetch').checked;
   const kind=type,baseline=JSON.stringify(doc.data);
   const plan=await api('/api/scene/edit-audio-registration',{
    document:{...sceneEditProjection(doc.data),scene:'draft'},kind,name,previous:oldName,
    file:oldName===null||file!==oldPath?'./'+file:null,critical,prefetch
   },{quiet:true});
   if(!active()||type!==kind||selectedName!==oldName||JSON.stringify(doc.data)!==baseline)return;
   if(nameInput.value.trim()!==name||draftFile!==file||get('scene-audio-critical').checked!==critical||get('scene-audio-prefetch').checked!==prefetch)return;
   stopTrial();stopSceneAudio(type);audio.clearCache();
   const edited=preserveSceneRegistryOrder(doc.data,plan,{kind,previous:oldName,replacement:name});
   mutate(d=>{
    for(const key of ['assets','asset_order','critical','prefetch'])d[key]=edited[key];
    if(Object.hasOwn(d,'scroll_groups'))d.scroll_groups=edited.scroll_groups;
   },{full:false});
   if(type==='bgm')audio.renameSelection(oldName,name);
   updateAudioControls();selectRegistration(name);dialog.querySelector('.dialog-error').hidden=true;dismissNotice();status.textContent=`${type}.${name} を反映しました。シーンの保存で確定します。`;
  });
  dialog.addEventListener('keydown',event=>{if(!event.isComposing&&(event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='s'){event.preventDefault();event.stopPropagation();if(!get('scene-audio-apply').disabled)get('scene-audio-apply').click();}});
  get('scene-audio-delete').onclick=()=>attempt(async()=>{
   if(selectedName===null||!canLeave()||!confirm(`${type}.${selectedName} の登録を削除しますか？${type==='se'?' 関連するSE参照も解除します。':''} 音源ファイルは削除しません。`))return;
   const name=selectedName,kind=type,baseline=JSON.stringify(doc.data);
   const edited=await editSceneAudioRegistration(doc.data,kind,name,null);
   if(!active()||type!==kind||selectedName!==name||JSON.stringify(doc.data)!==baseline)return;
   stopTrial();stopSceneAudio(type);mutate(d=>Object.assign(d,edited),{full:false});updateAudioControls();selectRegistration(Object.keys(existing())[0]??null);status.textContent=`${type}.${name} の登録を削除しました。`;
  });
  selectRegistration(Object.hasOwn(existing(),initialName)?initialName:(Object.keys(existing())[0]??null));
  await refreshFiles();
 }
 return {editSceneAudio,editSceneAudioRegistration};
}
