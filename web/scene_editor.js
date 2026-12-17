'use strict';
/* Scene Studio: implementation of the supplied SceneEditor UI workflow.
 * Scene coordinates are Cocos world coordinates (1280x720, origin centre,
 * Y upward). Canvas uses actual texture bounds; no CSS-sized placeholders.
 */
const SceneStudio=(()=>{
 const W=1280,H=720,ROOT='assets/';
 function updateIsometric(record,iso,fromWorld,px=record.px,py=record.py){
  if(!iso){record.px=px;record.py=py;return true;}
  const core=clock();
  if(!core.iso_calculate(iso.x,iso.y,iso.z,iso.tile_width,iso.tile_height,Number(iso.snap),
   Number(fromWorld),Number(px??0),Number(py??0)))return false;
  const [x,y,z,outX,outY]=Array.from({length:5},(_,index)=>core.iso_value(index));
  Object.assign(record,{isometric:{...iso,x,y,z},px:outX,py:outY});
  return true;
 }
 function syncIsoFromWorld(record,px,py){return updateIsometric(record,record.isometric,true,px,py);}
 function createIsoAtWorld(px,py){
  const core=clock(),record={px,py};
  const iso={x:0,y:0,z:0,tile_width:core.iso_default_tile(0),tile_height:core.iso_default_tile(1),snap:false};
  if(!updateIsometric(record,iso,true))throw Error('等角座標の範囲外です。');
  return record.isometric;
 }

 const LABELS={'image':'画像','button':'ボタン','toggle button':'トグル','window':'スライス画像','animation':'アニメーション'};
 let imageCache=new Map(),visible=new Set(),toggleStates=new Map(),selected='',selectedKeys=new Set(),marquee=null,pan={x:0,y:0},zoom=1,
     groupVisibility=new Map(),groupOffsets=new Map(),animationFrame=0,animationTimer=null,
     showGrid=false,snap=true,snapAlign=true,snapGap=true,snapStep=1,snapGuides=[],drag=null,panDrag=null,previewPress=null,skipClick=false,renderPending=false,drawEditorPending=false,version=0,searchText='',animationInfo=new Map(),previewAnimationTimer=null,previewAnimationPlaying=true,playingAudio=new Map(),audioCache=new Map(),pausedAnimations=new Set(),animationEpoch=new Map(),allowHcaDecoder=false,sceneContextMenu=null,assetClipboard=null,pasteCount=0,layerDragKey=null,expandedScrollGroups=new Set(),editorPreviewSync=false;
 let previewClock, previewClockLifecycle, previewDocument=null,previewLayers=[],previewFindings=[],previewBackdrop=false;
 const previewData=()=>previewDocument??state.doc?.data;
 function previewRoots(){return previewDocument?readEntries(previewDocument):normalized();}
 function previewScrollGroups(){return scrollGroups(previewData());}
 function clearPreviewPress(){
  const press=previewPress;
  previewPress=null;
  previewClock?.preview_input_cancel();
  const canvas=press&&el('preview');
  if(canvas?.hasPointerCapture?.(press.id)){
   try{canvas.releasePointerCapture(press.id);}
   catch(error){if(error.name!=='NotFoundError')throw error;}
  }
 }
 const NUDGE_STEP=1, NUDGE_LARGE_STEP=10, POSITION_LIMIT=1000000;
 const ARROW_DIRECTIONS={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,1],ArrowDown:[0,-1]};
 let nudgeSession=null,selectionInitialized=false,renderedDoc=null,layerSelectionAnchor=null;
 const SCROLL_HANDLE_HEIGHT=22, SCROLL_HANDLE_MAX_WIDTH=220,
       SCROLL_HANDLE_FONT=12, SCROLL_HANDLE_PADDING=6, SCROLL_BORDER_HIT=5, SCROLL_DRAG_THRESHOLD=3;
 let scrollDrag=null,scrollMoveEnabled=false;
 function endNudge(){nudgeSession=null;}
 const AUDIO_PAGE_SIZE=50;
 const audioVolume={bgm:0.25,se:0.35},audioGeneration={bgm:0,se:0};
 let previewBgmName='',activeBgmName='',pendingBgm=null;
 const AUDIO_READY_TIMEOUT_MS=15000;
 const MAX_ANIMATION_SHEETS=12, ANIMATION_POLL_MS=160;
 const animationSheets=new Map(),lastAnimationImage=new Map();
 const groups=['image','button','toggle button','window','animation'];
 const PLIST_GROUPS=new Set(['image','button','toggle button']);
 const CONVERTIBLE_GROUPS=new Set([...PLIST_GROUPS,'window']);
 const TOGGLE_GROUP_MIN_MEMBERS=2;
 const TARGET_EVENTS=new Set(['hide','show_existing']);
 let togglePreviewConfig=new Map();
 const STATE_NAMES={'button':['idle','on push'],'toggle button':['off','on']};
 const STATE_LABELS={'idle':'押下前','on push':'押下中','off':'OFF','on':'ON'};
 const BUTTON_DEFAULT_WIDTH=240,BUTTON_MAX_WIDTH=8192,BUTTON_DEFAULT_PRESS_SCALE=.9;
 const MAX_SCENE_ROUTES=64;
 const BUTTON_REPEAT_SUFFIX=':repeat';
 const BUTTON_RIGHT_SUFFIX=':right';
 const BUTTON_PREVIEW_MAX_WIDTH=320,BUTTON_PREVIEW_MAX_HEIGHT=140;
 function buttonPressScale(record){
  const scale=record.press_scale;
  if(typeof scale!=='number')return 1;
  const validated=clock().button_press_scale(scale);
  return Number.isNaN(validated)?1:validated;
 }
 function buttonVisualActive(entry,active){
  return active&&(entry.group!=='button'||clock().button_uses_pressed_image(
   Number(Object.hasOwn(entry.item,'press_scale')),entry.item.press_scale)!==0);
 }
 const isPlist=path=>/\.plist$/i.test(path);
 const id=key=>'scene-'+key;
 const el=key=>document.getElementById(id(key));
 let previewRootInput='',previewRootOrder=[];
 function readEntries(d=state.doc?.data||{},useDraftOrder=true){
  const raw=d.assets||{},ui=raw.ui||{},anim=raw.animation||{};
  const all=groups.flatMap(group=>Object.entries((group==='animation'?anim:ui[group])||{})
    .filter(([name,item])=>item&&typeof item==='object'&&!Array.isArray(item))
    .map(([name,item])=>({name,item,group,key:group+'/'+name,ref:(group==='animation'?'animation.':'ui.'+group+'.')+name})));
  if(!useDraftOrder)return all;
  const input=JSON.stringify([all.map(entry=>entry.ref),Array.isArray(d.asset_order)?d.asset_order:[]]);
  if(input!==previewRootInput){
   const core=clock();
   writePreviewLayoutInput(core,input);
   const count=core.preview_roots_read();
   if(count<0)throw Error('Invalid Scene preview root order');
   previewRootOrder=Array.from({length:count},(_,index)=>core.preview_root_at(index));
   previewRootInput=input;
  }
  return previewRootOrder.map(index=>all[index]);
 }
 function clock(){
  if(!previewClock){
   const bytes=Uint8Array.from(atob(window.__SCENE_PREVIEW_WASM_B64__),char=>char.charCodeAt(0));
   previewClock=new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
  }
  return previewClock;
 }
 function writePreviewLayoutInput(core,input){
  const bytes=new TextEncoder().encode(input),ptr=core.preview_layout_buffer(bytes.length);
  if(!ptr)throw Error('Scene preview layout exceeds the size limit');
  new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
 }
 function validSceneName(name){
  const core=clock();
  writePreviewLayoutInput(core,name);
  return Boolean(core.preview_scene_name_valid());
 }
 function frameFor(entry){
  const key=JSON.stringify([entry.item.file,entry.item.key]);
  const info=animationInfo.get(key);
  if(!info){
   const request={pending:true};
   animationInfo.set(key,request);
   api('/api/scene/animation-info',{entry:entry.item}).then(result=>{
    if(animationInfo.get(key)!==request)return;
    const m=(result.movements||[]).find(m=>m.name===entry.item.key);
    animationInfo.set(key,m||{duration:1,fps:60,loop:false});drawSoon(true);
   }).catch(error=>{
    if(animationInfo.get(key)===request)
     animationInfo.set(key,{duration:1,fps:60,loop:false,error:error.message});
   });
   return 0;
  }
  if(info.pending||pausedAnimations.has(entry.key))return 0;
  const count=Math.min(0xffffffff,Math.max(1,Number(info.duration)||1));
  const ticks=Math.max(0,animationFrame-(animationEpoch.get(entry.key)||0));
  return clock().clip_frame(ticks,Number(info.fps)||60,count,Number(Boolean(info.loop)));
 }
 function stopSceneAnimation(){
  if(previewAnimationTimer!==null)clearInterval(previewAnimationTimer);
  previewAnimationTimer=null;
  previewClockLifecycle?.abort();previewClockLifecycle=null;
 }
 function beginSceneAnimation(){
  stopSceneAnimation();
  animationFrame=0;
  clock().preview_seek(performance.now(),animationFrame);
  previewClockLifecycle=new AbortController();
  const {signal}=previewClockLifecycle;
  let pagePresent=true;
  const foreground=()=>pagePresent&&!document.hidden;
  const update=()=>clock().preview_foreground(performance.now(),Number(foreground()));
  document.addEventListener('visibilitychange',update,{signal});
  window.addEventListener('pagehide',()=>{pagePresent=false;update();},{signal});
  window.addEventListener('pageshow',()=>{pagePresent=true;update();},{signal});
  update();
  previewAnimationTimer=setInterval(()=>{
   if(state.route!=='scene'||!state.doc||!document.getElementById('scene-preview')){stopSceneAnimation();return}
   if(!previewAnimationPlaying||!foreground())return;
   const next=clock().preview_frame(performance.now());
   if(next===animationFrame)return;
   const animated=previewSnapshot().entries.filter(e=>e.group==='animation'&&!pausedAnimations.has(e.key));
   const previous=animated.map(frameFor);
   animationFrame=next;
   // Avoid redrawing the full 1280x720 preview after a non-looping
   // movement reaches its final frame or while no movement is active.
   if(animated.some((entry,index)=>frameFor(entry)!==previous[index]))drawSoon(true);
  },50);
 }
 function audioSource(name,type='se',data=previewData()){
  const records=data?.assets?.[type]||{};
  const reference=Object.hasOwn(records,name)?records[name]:null;
  return typeof reference?.file==='string'?reference.file.replace(/^\.\//,''):'';
 }
 function audioPreviewData(source){
  if(!source)return Promise.reject(Error('音源が未設定です。'));
  if(source.toLowerCase().endsWith('.hca')&&!allowHcaDecoder)
   return Promise.reject(Error('HCA試聴は「音声素材」で外部デコーダーを許可してください。'));
  const key=source+'|'+(allowHcaDecoder?'hca':'native');
  const cached=audioCache.get(key);
  if(cached?.pending)return cached.pending;
  const known=cached?.value;
  const query='/api/audio/preview?scene=1&path='+encodeURIComponent(source)+(allowHcaDecoder?'&allow_hca=1':'')+
   (known?'&known_sha256='+encodeURIComponent(known.sha256):'');
  const entry={value:known,pending:null};
  entry.pending=api(query,undefined,{quiet:true}).then(result=>{
   if(known&&result.sha256===known.sha256&&!result.uri)return known;
   if(!result.uri)throw Error('音声のプレビューデータを取得できませんでした。');
   return result;
  }).then(result=>{entry.value=result;entry.pending=null;return result;},error=>{
   if(audioCache.get(key)===entry)audioCache.delete(key);
   throw error;
  });
  audioCache.delete(key);
  if(audioCache.size>=4)audioCache.delete(audioCache.keys().next().value);
  audioCache.set(key,entry);
  return entry.pending;
 }
 function audioPreviewUri(source){return audioPreviewData(source).then(result=>result.uri);}
 function updateAudioVolume(type,percent){
  audioVolume[type]=clock().audio_gain(percent);
  for(const [player,entry] of playingAudio)if(entry.type===type)player.volume=audioVolume[type];
 }
 function cancelPendingBgm(){
  if(pendingBgm){const request=pendingBgm;pendingBgm=null;clock().cancel_preview_bgm(request.musicTicket);request.cancel?.();if(request.player)releasePlayer(request.player);}
 }
 function prepareAudio(player,request){
  return new Promise((resolve,reject)=>{
   let timeout;
   const finish=error=>{clearTimeout(timeout);player.removeEventListener('canplay',ready);player.removeEventListener('error',failed);request.cancel=null;error?reject(error):resolve();};
   const ready=()=>finish(),failed=()=>finish(Error('音源をデコードできません。'));
   request.cancel=()=>finish(Error('再生要求が取り消されました。'));
   timeout=setTimeout(()=>finish(Error('音源の準備がタイムアウトしました。')),AUDIO_READY_TIMEOUT_MS);
   player.addEventListener('canplay',ready,{once:true});player.addEventListener('error',failed,{once:true});
   if(player.readyState>=3)ready();else {player.preload='auto';player.load();}
  });
 }
 function currentBgmPlayer(){
  return [...playingAudio].find(([player,entry])=>entry.type==='bgm'&&entry.sha256&&!player.paused);
 }
 function playAttachedEffect(item){
  const data=previewData(),names=Object.keys(data.assets?.se??{}),core=clock();
  writePreviewLayoutInput(core,JSON.stringify([{se:item.se},names]));
  const index=core.preview_attached_effect();
  if(index>=0)void playSceneSound(names[index],'se',data);
  else if(index===-2)notice(`効果音「${item.se}」の参照が不正です。`,true);
 }
 async function playSceneSound(name,type='se',data=previewData(),transition=null){
  if(!name)return;
  const current=state.doc,source=audioSource(name,type,data);
  let preview=previewData();
  let navigation=transition;
  if(!source){notice(`音声「${name}」は登録されていません。`,true);return;}
  const request={name,source,player:null,cancel:null,effect:0,musicTicket:0};
  if(type==='bgm'){
   audioGeneration.bgm++;cancelPendingBgm();pendingBgm=request;updateAudioControls();
  }else{
   const core=clock();
   writePreviewLayoutInput(core,name);
   request.effect=core.reserve_effect();
   if(!request.effect)return;
  }
  const generation=audioGeneration[type];
  const stillCurrent=()=>state.route==='scene'&&state.doc===current&&previewData()===preview&&
   generation===audioGeneration[type]&&audioSource(name,type,data)===source&&(!navigation||navigation.current());
  const commit=()=>{
   if(!navigation)return;
   navigation.commit();preview=previewData();navigation=null;
  };
  let player=null;
  try{
   const requestBgm=playing=>api('/api/scene/bgm-preview',{
    bgm:data.assets.bgm,name,allow_hca:allowHcaDecoder,...(playing&&{playing}),
   },{quiet:true});
   let result=type==='bgm'?await requestBgm(currentBgmPlayer()?.[1].sha256):await audioPreviewData(source);
   if(!stillCurrent())return;
   if(type==='bgm'&&result?.retain_bgm&&!result.uri&&currentBgmPlayer()?.[1].sha256!==result.sha256)
    result=await requestBgm();
   if(!stillCurrent())return;
   if(!result)return;
   let musicTicket=0;
   if(type==='bgm'){
    const existing=currentBgmPlayer();
    const core=clock();writePreviewLayoutInput(core,result.sha256);
    musicTicket=core.prepare_preview_bgm(Number(!existing));
    request.musicTicket=musicTicket;
    if(!musicTicket)throw Error('BGMの再生要求を準備できません。');
    if(existing&&core.retain_preview_bgm(musicTicket)){
     existing[1].name=name;existing[1].source=source;existing[1].carried=false;
     activeBgmName=name;pendingBgm=null;commit();return;
    }
   }
   if(!result.uri)throw Error('Preview audio data is unavailable');
   player=new Audio(result.uri);request.player=player;player.volume=audioVolume[type];
   if(type==='bgm'){
    player.loop=true;await prepareAudio(player,request);
    if(!stillCurrent())return;
    const start=()=>startPreparedBgm(request,musicTicket,result.sha256,stillCurrent);
    try{if(await start())commit();}
    catch(error){
     if(error.name!=='NotAllowedError'||!transition||!stillCurrent()||
        !clock().await_preview_bgm_permission(musicTicket))throw error;
     request.resume=async()=>{
      try{if(!await start()&&pendingBgm===request)cancelPendingBgm();}
      catch(error){
       if(error.name!=='NotAllowedError'&&pendingBgm===request){cancelPendingBgm();notice(error.message,true);}
      }finally{updateAudioControls();}
     };
     for(const entry of playingAudio.values())if(entry.type==='bgm')entry.carried=true;
     commit();
    }
    return;
   }
   if(request.effect&&!clock().start_effect(request.effect))return;
   trackScenePlayer(request,type,result.sha256);
   await player.play();
   if(!stillCurrent()){
    untrackScenePlayer(player);
    releasePlayer(player);
   }
  }catch(error){
   if(player){if(untrackScenePlayer(player)&&type==='bgm')activeBgmName='';releasePlayer(player);}
   if(stillCurrent())notice(`音声「${name}」を再生できません：${error.message}`,true);
  }finally{
   if(request.effect)clock().release_effect(request.effect);
   const waiting=pendingBgm===request&&request.resume;
   if(player&&!waiting&&!playingAudio.has(player))releasePlayer(player);
   if(pendingBgm===request&&!waiting){pendingBgm=null;clock().cancel_preview_bgm(request.musicTicket);}
   updateAudioControls();
  }
 }
 async function startPreparedBgm(request,ticket,sha256,stillCurrent){
  if(!stillCurrent())return false;
  const player=request.player;
  // Start silently so the old track remains audible until the new player accepts playback.
  player.muted=true;await player.play();
  if(!stillCurrent()||clock().finish_preview_bgm(ticket)!==2)return false;
  for(const [old,entry] of playingAudio)if(entry.type==='bgm'){playingAudio.delete(old);releasePlayer(old);}
  activeBgmName=request.name;pendingBgm=null;player.muted=false;
  trackScenePlayer(request,'bgm',sha256);
  return true;
 }
 function trackScenePlayer(request,type,sha256){
  const {player,name,source,effect}=request;
  playingAudio.set(player,{type,name,source,sha256,effect});
  request.effect=0;
  const release=()=>{
   if(!untrackScenePlayer(player))return;
   releasePlayer(player);
   if(type==='bgm'){activeBgmName='';updateAudioControls();}
  };
  player.addEventListener('ended',release,{once:true});player.addEventListener('error',release,{once:true});
 }
 function playSelectedPreviewBgm(name=previewBgmName){
  if(pendingBgm?.name===name&&pendingBgm.resume)return pendingBgm.resume();
  return playSceneSound(name,'bgm');
 }
 function untrackScenePlayer(player){
  const entry=playingAudio.get(player);
  if(!entry)return false;
  playingAudio.delete(player);
  if(entry.effect)clock().release_effect(entry.effect);
  return true;
 }
 function releasePlayer(player){player.pause();if(player.removeAttribute){player.removeAttribute('src');player.load?.();}else player.src='';}
 function pruneSceneAudio(){
  for(const [player,entry] of playingAudio){
   if(entry.carried||audioSource(entry.name,entry.type)===entry.source)continue;
   if(entry.type==='bgm'){stopSceneAudio('bgm');continue;}
   untrackScenePlayer(player);releasePlayer(player);
  }
 }
 function stopSceneAudio(type){
  for(const kind of ['bgm','se'])if(!type||kind===type)audioGeneration[kind]++;
  if(!type||type==='bgm'){cancelPendingBgm();previewClock?.stop_preview_bgm();}
  if((!type||type==='se')&&previewClock)previewClock.clear_effects();
  for(const [player,entry] of playingAudio)if(!type||entry.type===type){untrackScenePlayer(player);releasePlayer(player);}
  if(!type||type==='bgm'){activeBgmName='';updateAudioControls();}
 }
 function updateAudioControls(){
  const select=el('preview-bgm');if(!select)return;
  const names=Object.keys(previewData()?.assets?.bgm||{});
  if(!names.includes(previewBgmName)){
   previewBgmName=automaticPreviewBgm(names);
  }
  const choices=names.length===1?names:['',...names];
  if(JSON.stringify([...select.options].map(o=>o.value))!==JSON.stringify(choices))
   select.replaceChildren(...choices.map(name=>new Option(name||(names.length?'選択してください':'未登録'),name)));
  select.value=previewBgmName;select.disabled=!names.length;
  el('bgm-play').disabled=!previewBgmName;
  el('bgm-stop').disabled=!activeBgmName&&!pendingBgm;
  el('bgm-status').textContent=pendingBgm?`${pendingBgm.resume?'再生許可待ち':'準備中'}: ${pendingBgm.name}${activeBgmName?' / 再生中: '+activeBgmName:''}`:activeBgmName?`BGM: ${activeBgmName}`:'';
  el('bgm-status').title=activeBgmName?`再生・読み込み中: ${activeBgmName}`:'';
 }
 function automaticPreviewBgm(names){
  const core=clock();
  writePreviewLayoutInput(core,JSON.stringify([names,null]));
  return names[core.preview_bgm_select()]??'';
 }
 function soundOptions(current=''){
  const names=Object.keys(state.doc?.data?.assets?.se||{});
  return ['<option value="">（なし）</option>',...names.map(name=>`<option value="${esc(name)}" ${name===current?'selected':''}>${esc(name)}</option>`),...(current&&!names.includes(current)?[`<option value="${esc(current)}" selected>${esc(current)}（未登録）</option>`]:[])].join('');
 }
 function record(entry){const d=state.doc?.data;if(!d)return null;return entry.group==='animation'?d.assets.animation[entry.name]:d.assets.ui[entry.group][entry.name]}
 // A preview interaction must not override edited initial states or group
 // membership. This also handles document snapshots restored by Undo/Redo.
 function syncTogglePreviewConfig(entries){
  const next=new Map(entries.filter(e=>e.group==='toggle button').map(e=>[e.key,{group:e.item.group||'',on:e.item.default==='on'}]));
  const changed=new Set(),affectedGroups=new Set();
  for(const key of new Set([...togglePreviewConfig.keys(),...next.keys()])){
   const before=togglePreviewConfig.get(key),after=next.get(key);
   if(before&&after&&before.group===after.group&&before.on===after.on)continue;
   changed.add(key);
   if(before?.group)affectedGroups.add(before.group);
   if(after?.group)affectedGroups.add(after.group);
  }
  for(const [key,config] of next)if(affectedGroups.has(config.group))changed.add(key);
  for(const key of changed)toggleStates.delete(key);
  togglePreviewConfig=next;
 }
 function normalized(){
  const entries=readEntries(),keys=new Set(entries.map(e=>e.key));
  if(!previewDocument)syncTogglePreviewConfig(entries);
  for(const key of selectedKeys)if(!keys.has(key))selectedKeys.delete(key);
  if(!keys.has(selected)){
   const name=selected.slice(selected.indexOf('/')+1),candidates=selected?entries.filter(e=>e.name===name&&CONVERTIBLE_GROUPS.has(e.group)):[];
   selected=[...selectedKeys].at(-1)||(selected||!selectionInitialized?(candidates.length===1?candidates[0].key:entries[0]?.key||''):'');
  }
  selectionInitialized=true;
  if(selected&&!selectedKeys.has(selected))selectedKeys=new Set([selected]);
  state.sceneSelected=selected;
  return entries;
 }
 const rasterKeys=new Map();
 function signature(e,active=false){
  const record=e.item;
  const state=active?'active':'normal';
  let parameters;
  if(e.group==='button'){
   // The raster endpoint validates both states before drawing the selected one.
   parameters={states:record.state,repeat_width:record.repeat_width,press_scale:record.press_scale};
  }else{
   const selected=e.group==='toggle button'?record.state?.[active?'on':'off']:record;
   parameters={source:selected?.source,file:selected?.file,uv:selected?.uv};
  }
  const raw=JSON.stringify({group:e.group,state,parameters});
  if(rasterKeys.has(raw))return rasterKeys.get(raw);
  const core=clock(),bytes=new TextEncoder().encode(raw),pointer=core.preview_layout_buffer(bytes.length);
  if(!pointer)return raw;
  new Uint8Array(core.memory.buffer,pointer,bytes.length).set(bytes);
  const length=core.preview_raster_key();
  if(!length)return raw;
  const key=new TextDecoder().decode(new Uint8Array(core.memory.buffer,core.preview_raster_key_bytes(),length));
  if(rasterKeys.size>=96)rasterKeys.clear();
  rasterKeys.set(raw,key);
  return key;
 }
 function sceneAnimationStatus(){
  const status=el('render-status');if(!status)return;
  const loading=[...animationSheets.values()].filter(v=>v.status==='loading').length;
  const errors=[...animationSheets.values()].filter(v=>v.status==='error');
  status.textContent=loading?`アニメーション準備中 ${loading}件`:
     errors.length?`描画失敗 ${errors.length}件`:'';
  status.title=errors.length?errors[0].reason:'';
 }
 function sceneAnimationFrame(e,forcedFrame=null){
  const current=frameFor(e),info=animationInfo.get(JSON.stringify([e.item.file,e.item.key]));
  if(!info||info.pending)return null;
  const stableKey=JSON.stringify([e.key,e.item.file,e.item.key]);
  // Keep the first non-looping motion at frame zero while its sheet is prepared.
  // Otherwise it can finish playing before its first pixels reach the preview.
  const frame=forcedFrame===null&&!lastAnimationImage.has(stableKey)?0:(forcedFrame??current);
  const total=Math.min(0xffffffff,Math.max(1,Number(info.duration)||1));
  // First frame is a separate one-frame request. Waiting for the full
  // 12-frame PNG previously delayed *all* animation feedback.
  const firstFrameReady=lastAnimationImage.has(stableKey);
  const requestedFrame=firstFrameReady?frame:0;
  const core=clock(),start=core.preview_sheet_start(requestedFrame)>>>0;
  const count=core.preview_sheet_count(start,total);
  const key=JSON.stringify([e.item.file,e.item.key,start,count]);
  let data=animationSheets.get(key);
  if(!data){
   if(animationSheets.size>=MAX_ANIMATION_SHEETS){
    const evict=[...animationSheets].find(([,item])=>item.status!=='loading')?.[0]||animationSheets.keys().next().value;
    if(evict!==undefined)animationSheets.delete(evict);
   }
   data={status:'loading'};animationSheets.set(key,data);
   sceneAnimationStatus();
   // Sheet baking is scheduled on a Python worker. Polling returns immediately
   // and never puts all frame PNGs through the WebView bridge one by one.
   const fetchSheet=async()=>{
    if(state.route!=='scene'||!state.doc||animationSheets.get(key)!==data)return;
    try{
     const result=await api('/api/scene/animation-sheet',{entry:{file:e.item.file,key:e.item.key},start,count},{quiet:true});
     if(animationSheets.get(key)!==data)return;
     if(result.pending){setTimeout(fetchSheet,ANIMATION_POLL_MS);return;}
     // Each page is full-resolution. Large batches contain several pages,
     // not a single reduced-resolution thumbnail sheet.
     const loadPage=part=>new Promise((resolve,reject)=>{
      const sprite=new Image();
      sprite.onload=()=>resolve({image:sprite,start:part.start,count:part.count,
       columns:part.columns,tileWidth:part.tile_width,tileHeight:part.tile_height});
      sprite.onerror=()=>reject(Error('アニメーションシートを表示できません'));
      sprite.src=part.image;
     });
     const parts=result.pages||[result];
     const pages=await Promise.all(parts.map(loadPage));
     if(animationSheets.get(key)!==data)return;
     Object.assign(data,{status:'ready',pages,width:result.width,height:result.height,
      bounds:result.bounds,start:result.start,count:result.count});
     if(start===0){
      // Store the first frame before requesting later frames.
      sceneAnimationFrame(e,0);
      if(total>1)sceneAnimationFrame(e,1);
     }else if(start===1&&start+count<total){
      // Prefetch one more batch only; never bake an unlimited motion in the background.
      sceneAnimationFrame(e,start+count);
     }
     sceneAnimationStatus();drawSoon(true);
    }catch(error){data.status='error';data.reason=error.message;sceneAnimationStatus();drawSoon(true);}
   };
   fetchSheet();
  }
  if(data.status==='ready'){
   const page=data.pages.find(part=>frame>=part.start&&frame<part.start+part.count);
   if(!page)return null;
   const n=frame-page.start;
   const out={status:'ready',image:page.image,width:data.width,height:data.height,bounds:data.bounds,
    crop:[n%page.columns*page.tileWidth,Math.floor(n/page.columns)*page.tileHeight,
     page.tileWidth,page.tileHeight]};
   if(!firstFrameReady)animationEpoch.set(e.key,animationFrame);
   lastAnimationImage.set(stableKey,out);
   return out;
  }
  return lastAnimationImage.get(stableKey)||null;
 }
 // Window scale changes its raster dimensions, not the source frame thickness.
 const WINDOW_MAX_SIDE=8192,WINDOW_MAX_PIXELS=16777216;
 const WINDOW_MODES=['nine','horizontal','vertical'];
 const windowRasters=new WeakMap();
 function windowDimensions(record){
  const core=clock();
  return [core.window_scaled_dimension(Number(record.size?.width),Number(record.sx??1)),
   core.window_scaled_dimension(Number(record.size?.height),Number(record.sy??1))];
 }
 function windowSliceMode(record){return record?.slice_mode===undefined?'nine':record.slice_mode;}
 function windowSliceModeLabel(record){return ({nine:'9スライス',horizontal:'左右3スライス',vertical:'上下3スライス'})[windowSliceMode(record)];}
 function prepareWindow(record,source,raster=false){
  const {size,slice}=record;
  return clock().window_patches(size.width,size.height,record.sx??1,record.sy??1,
    slice.left,slice.right,slice.top,slice.bottom,WINDOW_MODES.indexOf(windowSliceMode(record)),
    Number((record.fill??'repeat')==='repeat'),source?.width??0,source?.height??0,
    raster?WINDOW_MAX_SIDE:0,raster?WINDOW_MAX_PIXELS:0);
 }
 function windowGeometryError(record,source=null){
  const size=record.size||{},slice=record.slice||{},values=[size.width,size.height,slice.left,slice.right,slice.top,slice.bottom];
  if(values.some(v=>!Number.isInteger(v)||v<0||v>WINDOW_MAX_SIDE))return '幅・高さ・分割幅は0〜8192の整数で指定してください。';
  if(size.width<1||size.height<1)return '幅・高さは1〜8192の整数で指定してください。';
  const mode=windowSliceMode(record);
  if(!WINDOW_MODES.includes(mode))return '分割方式が不正です。';
  if(record.fill!==undefined&&!['repeat','stretch'].includes(record.fill))return '描画方式が不正です。';
  if(prepareWindow(record,source))return '';
  // Explain rejected editor fields after Rust has checked the geometry.
  const [w,h]=windowDimensions(record),horizontal=slice.left+slice.right,vertical=slice.top+slice.bottom;
  if(w<1||h<1)return '倍率適用後のサイズが1px未満です。';
  if(mode==='nine'){
   if(Math.min(slice.left,slice.right,slice.top,slice.bottom)<1)return '9スライスの各分割幅は1px以上で指定してください。';
   if(size.width<=horizontal||size.height<=vertical||w<=horizontal||h<=vertical)return '基本サイズ・倍率適用後のサイズとも中央領域を1px以上確保してください。';
   if(source&&(source.width<=horizontal||source.height<=vertical))return '元画像の中央領域を1px以上確保してください。';
  }else if(mode==='horizontal'){
   if(slice.left<1||slice.right<1)return '左右3スライスの左・右分割幅は1px以上で指定してください。';
   if(slice.top!==0||slice.bottom!==0)return '左右3スライスでは上・下分割は0にしてください。';
   if(size.width<=horizontal||w<=horizontal)return '基本サイズ・倍率適用後の幅とも中央領域を1px以上確保してください。';
   if(source&&source.width<=horizontal)return '元画像の中央領域を1px以上確保してください。';
  }else{
   if(slice.top<1||slice.bottom<1)return '上下3スライスの上・下分割幅は1px以上で指定してください。';
   if(slice.left!==0||slice.right!==0)return '上下3スライスでは左・右分割は0にしてください。';
   if(size.height<=vertical||h<=vertical)return '基本サイズ・倍率適用後の高さとも中央領域を1px以上確保してください。';
   if(source&&source.height<=vertical)return '元画像の中央領域を1px以上確保してください。';
  }
  return '倍率またはスライス画像の描画領域が不正です。';
 }
 function repeatPattern(ctx,tile,dx,dy,dw,dh){ctx.save();ctx.translate(dx,dy);ctx.fillStyle=ctx.createPattern(tile,'repeat');ctx.fillRect(0,0,dw,dh);ctx.restore();}
 function linearContext(canvas){
  const ctx=canvas.getContext('2d');
  ctx.imageSmoothingEnabled=true;
  ctx.imageSmoothingQuality='low';
  return ctx;
 }
 function scaledTile(source,sx,sy,sw,sh,dw,dh){const tile=document.createElement('canvas');tile.width=Math.max(1,dw);tile.height=Math.max(1,dh);const tc=linearContext(tile);tc.drawImage(source.image,sx,sy,sw,sh,0,0,tile.width,tile.height);return tile;}
 function windowRaster(record,source){
  const error=windowGeometryError(record,source);if(error)throw Error(error);
  if(!prepareWindow(record,source,true))throw Error('プレビューの描画サイズが上限を超えています。');
  const core=clock();
  const w=core.window_output_extent(0),h=core.window_output_extent(1);
  const {left:l,right:r,top:t,bottom:b}=record.slice,mode=windowSliceMode(record),fill=record.fill??'repeat';
  const key=JSON.stringify([w,h,l,r,t,b,fill,mode,source.width,source.height]);
  const cached=windowRasters.get(record);if(cached?.key===key&&cached.source===source.image)return cached.canvas;
  const canvas=document.createElement('canvas');canvas.width=w;canvas.height=h;
  const ctx=linearContext(canvas);
  const count=core.window_patch_count();
  for(let patch=0;patch<count;patch++){
   const [x,y,sw,sh,dx,dy,dw,dh,tw,th]=Array.from({length:10},(_,field)=>core.window_patch_value(patch,field));
   if(tw===dw&&th===dh)ctx.drawImage(source.image,x,y,sw,sh,dx,dy,dw,dh);
   else repeatPattern(ctx,scaledTile(source,x,y,sw,sh,tw,th),dx,dy,dw,dh);
  }
  windowRasters.set(record,{key,source:source.image,canvas});return canvas;
 }
 function windowSourceRecord(record){return {file:record.file,...(record.uv?{uv:record.uv}:{})};}
 function drawScale(e,k){return e.group==='window'?1:value(e,k,1);}
 function imageFor(e,active=false){
  if(e.group==='animation')return sceneAnimationFrame(e);
  if(e.group==='window'){
   const source=imageFor({group:'image',item:windowSourceRecord(e.item)});if(!source)return null;
   if(windowGeometryError(e.item,source))return null;
   if(!prepareWindow(e.item,source,true))return null;
   const canvas=windowRaster(e.item,source);return {status:'ready',image:canvas,width:canvas.width,height:canvas.height};
  }
  active=buttonVisualActive(e,active);
  const sig=signature(e,active);const cached=imageCache.get(sig);
  if(cached)return cached.status==='ready'?cached:null;
  if(imageCache.size>=96)imageCache.clear();
  const request={status:'loading'};
  imageCache.set(sig,request);
  const current=()=>imageCache.get(sig)===request;
  const fail=reason=>{
   if(!current())return;
   Object.assign(request,{status:'error',reason});
   if(state.route==='scene')drawSoon();
  };
  api('/api/scene/image',{group:e.group,entry:e.item,state:active?'active':'normal',frame:e.group==='animation'?frameFor(e):0}).then(result=>{
   if(!current())return;
   const img=new Image();
   img.onload=()=>{
    if(!current())return;
    Object.assign(request,{status:'ready',image:img,width:result.width,height:result.height,bounds:result.bounds,approximation:result.approximation});
    if(state.route==='scene')drawSoon();
   };
   img.onerror=()=>fail('画像データを表示できません');
   img.src=result.image;
  }).catch(err=>fail(err.message));
  return null;
 }
 function sourceBounds(entry,data){
  const dims=entry.group==='window'?windowDimensions(entry.item):[];
  const w=data?.width||(Number.isFinite(dims[0])&&dims[0]>0?dims[0]:96),h=data?.height||(Number.isFinite(dims[1])&&dims[1]>0?dims[1]:72);
  const b=data?.bounds;
  return Array.isArray(b)&&b.length===4&&b.every(Number.isFinite)?b:[-w/2,-h/2,w/2,h/2];
 }
 function spritePlacement(e){
  return {px:value(e,'px'),py:value(e,'py'),r:value(e,'rotate'),
   sx:drawScale(e,'sx'),sy:drawScale(e,'sy'),flipX:!!e.item.flip_x,flipY:!!e.item.flip_y};
 }
 function spriteCore(g,press=1){
  const core=clock();
  core.sprite_geometry(g.px,g.py,g.sx,g.sy,g.r,Number(g.flipX)+2*Number(g.flipY),press);
  return core;
 }
 function spriteCorners(g,b,topFirst){
  const core=spriteCore(g);
  core.sprite_corners(...b,Number(topFirst));
  return Array.from({length:4},(_,index)=>[core.sprite_corner(index,0),core.sprite_corner(index,1)]);
 }
 function entryCorners(e,data=imageFor(e)){
  return spriteCorners(spritePlacement(e),sourceBounds(e,data),false);
 }
 function localHit(e,p,data=imageFor(e),tolerance=0){
  const [left,bottom,right,top]=sourceBounds(e,data);
  return Boolean(spriteCore(spritePlacement(e)).sprite_hit(p.x,p.y,
   left-tolerance,bottom-tolerance,right+tolerance,top+tolerance));
 }
 function value(e,k,defaultValue=0){const v=Number(e.item[k]??defaultValue);return Number.isFinite(v)?v:defaultValue}
 function canvasContext(canvas){if(!canvas)return null;const ctx=linearContext(canvas);ctx.clearRect(0,0,W,H);ctx.fillStyle='#1a202c';ctx.fillRect(0,0,W,H);return ctx}
 function drawBackdrop(ctx,d){const bg=d.assets?.background?.main;if(!bg)return;
   const cached=imageFor({group:'background',item:bg});
   if(!cached||cached.status!=='ready')return;
   const core=clock();
   if(core.backdrop_geometry(cached.width,cached.height))
    ctx.drawImage(cached.image,...Array.from({length:4},(_,index)=>core.backdrop_source(index)),0,0,W,H);
 }
 function drawGrid(ctx){
  ctx.save();ctx.strokeStyle='#a3b2c51f';ctx.lineWidth=1;
  for(let x=0;x<=W;x+=120){ctx.beginPath();ctx.moveTo(x,0);ctx.lineTo(x,H);ctx.stroke()}
  for(let y=0;y<=H;y+=120){ctx.beginPath();ctx.moveTo(0,y);ctx.lineTo(W,y);ctx.stroke()}
  ctx.strokeStyle='#6ebad455';ctx.beginPath();ctx.moveTo(W/2,0);ctx.lineTo(W/2,H);ctx.moveTo(0,H/2);ctx.lineTo(W,H/2);ctx.stroke();ctx.restore();
 }
 // Text labels are children of an asset; the raster cache excludes offsets
 // so dragging/scaling a parent never re-rasterizes its text.
 const TEXT_MAX_PER_ASSET=32,TEXT_DEFAULT_SIZE=24,TEXT_DEFAULT_COLOR='#FFFFFFFF',
  TEXT_CACHE_PIXELS=67108864,TEXT_RENDER_CONCURRENCY=3,TEXT_RENDER_DEBOUNCE=150;
 let textRasterCache=new Map(),textRasterQueue=[],textRasterInFlight=0,textEditorView=null;
 function attachedTexts(e){return Array.isArray(e?.item?.texts)?e.item.texts.slice(0,TEXT_MAX_PER_ASSET):[];}
 function textLabelError(label){
  if(!label||typeof label!=='object'||Array.isArray(label))return 'テキストの設定が不正です。';
  const core=clock();
  writePreviewLayoutInput(core,JSON.stringify(label));
  switch(core.preview_text_validate()){
   case 0:return '';
   case 2:return '文字列は空白以外を含む2048文字・32行以下で入力してください。';
   case 3:return 'オフセットは±1000000の範囲の有限数で指定してください。';
   case 4:return 'フォントサイズは1～512pxの整数で指定してください。';
   case 5:return 'assets内のフォント（TTF・OTF・TTC）を選択してください。';
   case 6:return '色はRGBと透明度を指定してください。';
   default:return 'テキストの設定が不正です。';
  }
 }
 function textRasterKey(label){
  const core=clock();
  writePreviewLayoutInput(core,JSON.stringify(label));
  const length=core.preview_text_raster_key();
  return length?new TextDecoder().decode(new Uint8Array(core.memory.buffer,core.preview_text_raster_key_data(),length)):null;
 }
 function textRasterFor(label){
  const key=textRasterKey(label);
  if(key===null)return null;
  const cached=textRasterCache.get(key);
  if(cached)return cached;
  const job={status:'queued',key,label:{text:label.text,font:label.font,font_size:label.font_size,color:label.color,offset_x:0,offset_y:0}};
  job.promise=new Promise(resolve=>{job.complete=resolve;});
  textRasterCache.set(key,job);textRasterQueue.push(job);pumpTextRasters();return job;
 }
 function pumpTextRasters(){
  while(textRasterInFlight<TEXT_RENDER_CONCURRENCY&&textRasterQueue.length){
   const job=textRasterQueue.shift();
   if(textRasterCache.get(job.key)!==job){job.status='cancelled';job.complete(job);continue;}
   textRasterInFlight++;job.status='loading';
   (async()=>{
    try{
     const data=await api('/api/scene/text',{label:job.label},{quiet:true});
     if(textRasterCache.get(job.key)!==job){job.status='cancelled';return;}
     const img=new Image();img.src=data.image;await img.decode();
     if(textRasterCache.get(job.key)!==job){job.status='cancelled';return;}
     const pixels=[...textRasterCache.values()].reduce((n,item)=>n+(item.status==='ready'?item.width*item.height:0),0);
     if(pixels+data.width*data.height>TEXT_CACHE_PIXELS)throw Error('シーンのテキスト描画容量が上限を超えています。');
     Object.assign(job,{status:'ready',image:img,width:data.width,height:data.height});
    }catch(error){job.status='error';job.reason=error.message;}
    finally{job.complete(job);textRasterInFlight--;pumpTextRasters();if(state.route==='scene')drawSoon();}
   })();
  }
 }
 function pruneTextRasters(){
  const used=new Set();
  const add=labels=>{for(const label of labels){const key=textRasterKey(label);if(key!==null)used.add(key);}};
  for(const entry of drawnEntries(readEntries()))add(attachedTexts(entry));
  if(previewDocument)for(const entry of previewLayers)add(attachedTexts(entry));
  if(textEditorView&&!textEditorView.canvas.isConnected)textEditorView=null;
  if(textEditorView)add(textEditorView.labels);
  for(const [key,job] of textRasterCache)if(!used.has(key)){
   textRasterCache.delete(key);
   if(job.status==='queued'){job.status='cancelled';job.complete(job);}
  }
  textRasterQueue=textRasterQueue.filter(job=>textRasterCache.get(job.key)===job);
 }
 function textGeometry(e,label,raster,press=1){
  const core=clock();
  const flip=Number(Boolean(e.item.flip_x))+2*Number(Boolean(e.item.flip_y));
  return core.text_geometry(value(e,'px'),value(e,'py'),drawScale(e,'sx'),drawScale(e,'sy'),
   value(e,'rotate'),flip,label.offset_x,label.offset_y,raster.width,raster.height,press)?core:null;
 }
 function drawAttachedTexts(ctx,e,press=1,scroll=null){
  for(const label of attachedTexts(e)){
   const raster=textRasterFor(label);if(raster?.status!=='ready')continue;
   const core=textGeometry(e,label,raster,press);
   if(!core||(scroll&&!core.text_apply_scroll(scroll.x,scroll.y)))continue;
   ctx.save();ctx.transform(...Array.from({length:6},(_,index)=>core.text_matrix(index)));
   ctx.drawImage(raster.image,...Array.from({length:4},(_,index)=>core.text_destination(index)));ctx.restore();
  }
 }
 function attachedTextCorners(e){
  const points=[];
  for(const label of attachedTexts(e)){
   const raster=textRasterFor(label);if(raster?.status!=='ready')continue;
   const core=textGeometry(e,label,raster);
   if(!core)continue;
   for(let index=0;index<4;index++)points.push([core.text_corner(index,0),core.text_corner(index,1)]);
  }
  return points;
 }
 function attachedTextHit(e,p){
  return attachedTexts(e).some(label=>{const raster=textRasterFor(label);return raster?.status==='ready'&&
   Boolean(textGeometry(e,label,raster)?.text_hit(p.x,p.y));});
 }
 function drawImageEntry(ctx,e,active,scroll=null){
  const data=imageFor(e,active);
  // Warm the alternate composed raster before the first press. Scale mode
  // reuses the same normal raster and needs no extra bridge request.
  if(!active&&data&&e.group==='button'&&Object.hasOwn(e.item,'repeat_width')&&buttonVisualActive(e,true))imageFor(e,true);
  const press=active&&e.group==='button'?buttonPressScale(e.item):1;
  const placement=spritePlacement(e);
  const b=sourceBounds(e,data);
  const core=spriteCore(placement,press);
  const geometry={...placement,width:data?.width||96,height:data?.height||72,bounds:b,missing:!data};
  const ready=scroll?core.sprite_apply_scroll(scroll.x,scroll.y):core.sprite_draw_ready();
  if(!ready)return geometry;
  if(scroll){
   ctx.beginPath();
   ctx.rect(...Array.from({length:4},(_,index)=>core.sprite_clip(index)));
   ctx.clip();
  }
  core.sprite_raster_destination(...b);
  const destination=Array.from({length:4},(_,index)=>core.sprite_raster_value(index));
  ctx.save();ctx.transform(...Array.from({length:6},(_,index)=>core.sprite_matrix(index)));
  if(data&&data.status==='ready'){
   if(data.crop)ctx.drawImage(data.image,...data.crop,...destination);
   else ctx.drawImage(data.image,...destination);
  }
  else {ctx.fillStyle='#7b8ca633';ctx.strokeStyle='#a3b9d0';ctx.setLineDash([8,6]);ctx.fillRect(...destination);ctx.strokeRect(...destination);ctx.setLineDash([]);}
  ctx.restore();
  drawAttachedTexts(ctx,e,press,scroll);
  return geometry;
 }
 function corners(g){
  const b=g.bounds||[-g.width/2,-g.height/2,g.width/2,g.height/2];
  return spriteCorners(g,b,true);
 }
 function editHandles(g){
  const points=corners(g),top=[(points[0][0]+points[1][0])/2,(points[0][1]+points[1][1])/2];
  const center=[W/2+g.px,H/2-g.py];
  const nx=top[0]-center[0],ny=top[1]-center[1],length=Math.hypot(nx,ny)||1;
  return {corners:points,top,rotation:[top[0]+nx/length*55,top[1]+ny/length*55]};
 }
 function handleHit(event,entry){
  const p=toCanvas(event),im=imageFor(entry),g={...entry.item,width:im?.width||96,height:im?.height||72,
   bounds:sourceBounds(entry,im),r:value(entry,'rotate'),px:value(entry,'px'),py:value(entry,'py'),
   sx:drawScale(entry,'sx'),sy:drawScale(entry,'sy'),flipX:!!entry.item.flip_x,flipY:!!entry.item.flip_y};
  const h=editHandles(g),radius=14/Math.max(.25,zoom);
  if(Math.hypot(h.rotation[0]-p.x,h.rotation[1]-p.y)<=radius)return {mode:'rotate'};
  const index=h.corners.findIndex(pt=>Math.hypot(pt[0]-p.x,pt[1]-p.y)<=radius);
  return index>=0?{mode:'scale',corner:index}:null;
 }
 function polygon(ctx,points){ctx.beginPath();points.forEach(([x,y],i)=>i?ctx.lineTo(x,y):ctx.moveTo(x,y));ctx.closePath()}
 function scrollGroups(data=state.doc?.data){const g=data?.scroll_groups;return g&&typeof g==='object'?g:{}}
 // The original editor recalculates scene visibility from the CURRENT toggle
 // states. A hide event is not a permanent command, and initial ON toggles
 // must affect the first preview frame. Event children can contain toggles.
 function toggleIsOn(entry){return toggleStates.has(entry.key)?toggleStates.get(entry.key):entry.item.default==='on'}
 let previewEventTree='',previewEventChildren=[],previewLayerInput='',previewVisibilityInput='';
 function drawnEntries(entries,nativeLayers){
  const core=clock();
  const tree=JSON.stringify(entries.map(entry=>entry.group==='toggle button'?entry.item.events:null),
   ['type','asset','group','data','events']);
  if(tree!==previewEventTree){
   writePreviewLayoutInput(core,tree);
   const count=core.preview_events_read();
   if(count<0)throw Error('Invalid Scene preview event tree');
   previewEventChildren=Array.from({length:count},(_,i)=>[core.preview_event_child(i,0),core.preview_event_child(i,1)]);
   previewEventTree=tree;
  }
  const all=[...entries];
  for(const [ownerIndex,index] of previewEventChildren){
   const owner=all[ownerIndex],asset=owner.item.events[index].asset;
   all.push({group:asset.group,item:asset.data,name:asset.name||'追加表示',
     key:owner.key+':show:'+index,
     // Scene v2 scroll_groups.members stores the child's canonical asset ref,
     // not its event-tree location. Match the original Tk editor's full_key.
     ref:(asset.group==='animation'?'animation.':'ui.'+asset.group+'.')+asset.name,
     eventChild:true,ownerKey:owner.key,layer:Number(asset.layer),eventAsset:asset});
  }
  if(nativeLayers!==undefined){
   const byRef=new Map(all.map(entry=>[entry.ref,entry]));
   if(!Array.isArray(nativeLayers)||nativeLayers.length!==all.length||byRef.size!==all.length||
      new Set(nativeLayers).size!==all.length||nativeLayers.some(ref=>!byRef.has(ref)))
    throw Error('Invalid saved Scene preview layer plan');
   return nativeLayers.map(ref=>byRef.get(ref));
  }
  const indices=new Map(all.map((entry,index)=>[entry.key,index]));
  const rows=all.map(entry=>[entry.ref,entry.eventChild?indices.get(entry.ownerKey):null,
   Number.isSafeInteger(entry.layer)&&entry.layer>=0&&entry.layer<all.length?entry.layer:null]);
  const input=JSON.stringify(rows);
  if(input!==previewLayerInput){
   writePreviewLayoutInput(core,input);
   if(core.preview_named_layout_run()<0)throw Error('Invalid Scene preview layer entries');
   previewLayerInput=input;
  }
  return all.map((_,index)=>all[core.preview_layout_at(index)]);
 }
 // Existing assets remain in the normal layer list. Their visibility is
 // gated by references, not by a copied event-owned asset.
 function previewSnapshot(entries){
  const ordered=entries===undefined&&previewDocument?previewLayers:drawnEntries(entries??previewRoots());
  const indexByKey=new Map(ordered.map((entry,index)=>[entry.key,index]));
  const groups=Object.entries(previewScrollGroups()),groupNames=groups.map(([name])=>name),core=clock();
  const input=[ordered.map(entry=>{
   const events=Array.isArray(entry.item.events)?entry.item.events.filter(event=>event&&typeof event==='object')
    .map(({type,target,group})=>({type,target,group})):[];
   return [entry.ref,entry.eventChild?indexByKey.get(entry.ownerKey):null,
    entry.group==='toggle button',entry.group==='button',toggleIsOn(entry),events];
  }),groups.map(([name,group])=>[name,groupVisibility.get(name)??null,
   Array.isArray(group.members)?group.members.filter(member=>typeof member==='string'):[]])];
  const serialized=JSON.stringify(input);
  if(serialized!==previewVisibilityInput){
   writePreviewLayoutInput(core,serialized);
   if(!core.reach_run())throw Error('Scene の表示参照を解決できません。');
   previewVisibilityInput=serialized;
  }
  const visibleEntries=Array.from({length:core.reach_draw_count()},
   (_,index)=>ordered[core.reach_draw_at(index)]);
  const assignments=new Map(ordered.map((entry,index)=>[entry.key,groups[core.reach_group(index)]]));
  return {ordered,assignments,visibleKeys:new Set(visibleEntries.map(entry=>entry.key)),
   visibleGroups:new Set(groupNames.filter((_,index)=>core.reach_open(index))),entries:visibleEntries};
 }
 // A scroll group is a viewport, not a transform parent. Keep its position
 // in a transient drag draft until release, so autosave/Undo never see a
 // partially moved document. Members retain their world coordinates.
 function scrollDrawRecord(name,g){
  return scrollDrag?.name===name&&scrollDrag.record===g?{...g,px:scrollDrag.px,py:scrollDrag.py}:g;
 }
 function scrollGeometry(g){
  if(!g||!['px','py','width','height'].every(k=>typeof g[k]==='number'))return null;
  const core=clock(),axes=Number(Boolean(g.scroll_x))+2*Number(Boolean(g.scroll_y));
  return core.scroll_geometry(g.px,g.py,g.width,g.height,axes)?core:null;
 }
 function scrollFrame(g){
  const core=scrollGeometry(g);if(!core)return null;
  return {x:core.scroll_frame(0),y:core.scroll_frame(1),w:core.scroll_frame(2),h:core.scroll_frame(3)};
 }
 function scrollHandle(ctx,name,frame){
  const rect=el('edit')?.getBoundingClientRect();if(!rect?.width)return null;
  const unit=W/(rect.width*zoom),height=SCROLL_HANDLE_HEIGHT*unit,padding=SCROLL_HANDLE_PADDING*unit;
  const core=setupEditorCamera(true);
  core.editor_pointer(0,0);
  const left=core.editor_pointer_value(0),top=core.editor_pointer_value(1);
  core.editor_pointer(W,H);
  const right=core.editor_pointer_value(0),bottom=core.editor_pointer_value(1);
  if(frame.x>right||frame.x+frame.w<left||frame.y>bottom||frame.y+frame.h<top)return null;
  const label='移動: '+name,font=`${SCROLL_HANDLE_FONT*unit}px sans-serif`;
  ctx.save();ctx.font=font;const width=Math.min(right-left,SCROLL_HANDLE_MAX_WIDTH*unit,ctx.measureText(label).width+padding*2);ctx.restore();
  return {x:Math.max(left,Math.min(right-width,frame.x)),y:Math.max(top,Math.min(bottom-height,frame.y-height)),w:width,h:height,padding,font,label};
 }
 function scrollGroupHit(event,handlesOnly=false){
  if(!scrollMoveEnabled)return null;
  const canvas=el('edit'),ctx=canvas?.getContext('2d');if(!ctx)return null;
  const p=toCanvas(event),candidates=[];
  for(const [name,g] of Object.entries(scrollGroups()).reverse()){
   const frame=scrollFrame(g);if(!frame)continue;
   const handle=scrollHandle(ctx,name,frame);
   if(handle&&p.x>=handle.x&&p.x<=handle.x+handle.w&&p.y>=handle.y&&p.y<=handle.y+handle.h)return name;
   candidates.push([name,frame]);
  }
  if(handlesOnly)return null;
  const radius=SCROLL_BORDER_HIT*W/(canvas.getBoundingClientRect().width*zoom);
  for(const [name,{x,y,w,h}] of candidates){
   if(p.x<x-radius||p.x>x+w+radius||p.y<y-radius||p.y>y+h+radius)continue;
   if(Math.min(Math.abs(p.x-x),Math.abs(p.x-x-w),Math.abs(p.y-y),Math.abs(p.y-y-h))<=radius)return name;
  }
  return null;
 }
 function drawScrollOverlays(ctx){
  const frames=[];
  for(const [name,original] of Object.entries(scrollGroups())){
   const frame=scrollFrame(scrollDrawRecord(name,original));if(!frame)continue;
   const {x,y,w,h}=frame,active=scrollDrag?.name===name;
   ctx.save();ctx.setLineDash(active?[]:[10,5]);ctx.lineWidth=active?3:2;ctx.strokeStyle=active?'#ffbd63':'#3ed0df';ctx.strokeRect(x,y,w,h);ctx.restore();
   frames.push([name,frame]);
  }
  if(!scrollMoveEnabled)return;
  // Paint handles over all frames, in the same order used by hit-testing.
  for(const [name,frame] of frames){
   const h=scrollHandle(ctx,name,frame);if(!h)continue;
   ctx.save();ctx.fillStyle=scrollDrag?.name===name?'#ffbd63':'#3ed0df';ctx.fillRect(h.x,h.y,h.w,h.h);
   ctx.fillStyle='#15232e';ctx.font=h.font;ctx.textBaseline='middle';ctx.fillText(h.label,h.x+h.padding,h.y+h.h/2,Math.max(1,h.w-h.padding*2));ctx.restore();
  }
 }
 function beginScrollDrag(e,name){
  if(!scrollMoveEnabled)return;
  const record=scrollGroups()[name];if(!scrollFrame(record))return;
  const canvas=el('edit');endNudge();snapGuides=[];
  scrollDrag={name,record,data:state.doc.data,id:e.pointerId,start:toCanvas(e),clientX:e.clientX,clientY:e.clientY,px:record.px,py:record.py,moved:false};
  canvas.style.cursor='grabbing';canvas.setPointerCapture(e.pointerId);e.preventDefault();drawSoon();
 }
 function moveScrollDrag(e){
  const d=scrollDrag;if(!d||d.id!==e.pointerId)return;
  if(d.data!==state.doc?.data||scrollGroups()[d.name]!==d.record){cancelScrollDrag();return;}
  d.moved ||= Math.hypot(e.clientX-d.clientX,e.clientY-d.clientY)>=SCROLL_DRAG_THRESHOLD;
  if(!d.moved)return;
  const p=toCanvas(e),limit=n=>Math.max(-POSITION_LIMIT,Math.min(POSITION_LIMIT,n));
  const position=(origin,delta)=>limit(Math.abs(delta)<1e-7?origin:snap?Math.round((origin+delta)/snapStep)*snapStep:origin+delta);
  d.px=position(d.record.px,p.wx-d.start.wx);d.py=position(d.record.py,p.wy-d.start.wy);
  if(el('cursor'))el('cursor').textContent=`スクロール枠 ${d.name}：X ${d.px.toFixed(1)} / Y ${d.py.toFixed(1)}`;
  drawSoon();
 }
 function cancelScrollDrag(){
  const d=scrollDrag;if(!d)return;scrollDrag=null;
  const canvas=el('edit');if(canvas){canvas.style.cursor='crosshair';if(canvas.hasPointerCapture(d.id))canvas.releasePointerCapture(d.id);}
  if(el('cursor'))el('cursor').textContent='';drawSoon();
 }
 async function finishScrollDrag(e){
  moveScrollDrag(e);const d=scrollDrag;if(!d)return;
  cancelScrollDrag();
  if(!d.moved||d.data!==state.doc?.data||scrollGroups()[d.name]!==d.record||(d.px===d.record.px&&d.py===d.record.py))return;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const settings={...d.record,px:d.px,py:d.py};
  if(!scrollGeometry(settings))throw Error('スクロール枠の移動先が不正です。');
  const next=await planScrollGroupEdit(doc.data,d.name,d.name,settings);
  if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)return;
  mutate(raw=>{raw.scroll_groups=next.scroll_groups;},{full:false});
  if(el('cursor'))el('cursor').textContent=`スクロール枠 ${d.name}：X ${d.px.toFixed(1)} / Y ${d.py.toFixed(1)}`;
 }
 function applyInteraction(owner, navigate=false){
  const events=owner.item.events;
  // Toggle show/hide/viewport events are derived from the ON state, rather
  // than latched as permanent effects. Normal button viewport commands latch.
  if(owner.group==='button'&&Object.hasOwn(owner.item,'events')&&
    (!Array.isArray(events)||events.length)){
   const {visibleGroups,assignments}=previewSnapshot(),names=Object.keys(previewScrollGroups());
   const source=assignments.get(owner.key)?.[0]??null,core=clock();
   writePreviewLayoutInput(core,JSON.stringify([names.map(name=>[name,visibleGroups.has(name)]),source,events]));
   if(!core.scroll_apply_commands()){
    notice('スクロールグループの操作設定が不正です。',true);
    return;
   }
   names.forEach((name,index)=>{
    const override=core.scroll_group_override(index);
    if(override>=0)groupVisibility.set(name,Boolean(override));
   });
  }
  playAttachedEffect(owner.item);
  if(owner.item.transition){
   const result=previewTransitionResult(owner.item.transition);
   if(navigate&&result.destination){drawSoon();return navigatePreview(result.destination);}
   notice(result.message);
  }
  drawSoon();
 }
 function previewTransitionResult(transition){
  const core=clock(),condition=document.getElementById?.(id('preview-condition'))?.value||null;
  writePreviewLayoutInput(core,JSON.stringify([transition,condition]));
  const length=core.preview_transition_resolve();
  if(length>0){
   const bytes=new Uint8Array(core.memory.buffer,core.preview_transition_destination(),length);
   const destination=String.fromCharCode(...bytes);
   return {destination,message:'シーン遷移要求：'+destination};
  }
  switch(length){
   case 0:return {message:'選択した試験条件に一致する遷移先がありません。'};
   case -2:return {message:'ゲーム用の遷移先シーン名が不正です。'};
   case -3:return {message:'ゲーム用の遷移条件名が不正または重複しています。'};
   case -4:return {message:'ゲーム用の遷移条件の件数が不正です。'};
   default:return {message:'ゲーム用の遷移設定の形式が不正です。'};
  }
 }
 function setPreviewDocument(data,bgmReady=false,findings=[],layers=[],backdrop=false){
  const entries=data?layers:drawnEntries(readEntries());
  if(data){
   stopSceneAudio('se');
   if(!bgmReady){
    audioGeneration.bgm++;cancelPendingBgm();
    for(const entry of playingAudio.values())if(entry.type==='bgm')entry.carried=true;
   }
  }else stopSceneAudio();
  previewDocument=data;previewLayers=layers;previewFindings=findings;previewBackdrop=backdrop;previewBgmName='';
  clearPreviewPress();version++;
  toggleStates.clear();togglePreviewConfig.clear();
  groupVisibility.clear();groupOffsets.clear();
  pausedAnimations.clear();animationEpoch.clear();
  for(const entry of entries)
   if(entry.group==='animation')animationEpoch.set(entry.key,animationFrame);
  const back=document.getElementById?.(id('preview-back'));
  if(back)back.disabled=!previewDocument;
  const apply=document.getElementById?.(id('preview-apply'));
  if(apply)apply.disabled=Boolean(previewDocument);
  updateAudioControls();drawSoon();
 }
 async function navigatePreview(name){
  const editor=state.doc,sourceDocument=previewData(),sourceRevision=editor?.editRevision;
  const fromSavedScene=Boolean(previewDocument),core=clock();
  writePreviewLayoutInput(core,name);
  const request=core.preview_route_begin();
  if(request===0n)return;
  const current=()=>state.doc===editor&&state.route==='scene'&&previewData()===sourceDocument&&
   (fromSavedScene||editor?.editRevision===sourceRevision)&&core.preview_route_pending(request);
  try{
   const {data,layers,findings=[],resource_readiness:readiness}=await api('/api/scene/preview-open',{name},{quiet:true});
   if(!current())return;
   if(data?.scene!==name)throw Error('シーン名と遷移先が一致しません。');
   const backdrop=layers?.[0]==='background.main';
   const ordered=drawnEntries(readEntries(data,false),backdrop?layers.slice(1):layers??null);
   const bgm=automaticPreviewBgm(Object.keys(data.assets?.bgm??{}));
   const source=audioSource(bgm,'bgm',data);
   const commit=bgmReady=>{
    if(!current())return;
    writePreviewLayoutInput(core,data.scene);
    if(!core.preview_route_commit(request))return;
    setPreviewDocument(data,bgmReady,findings,ordered,backdrop);
    const warning=readiness?.critical_ready===false
     ?'（ゲーム開始に必要な素材・設定を確認できません。診断の詳細を確認してください）'
     :findings.length?`（ゲーム用の素材・設定に警告 ${findings.length} 件。診断の詳細を確認してください）`:'';
    notice('プレビュー：'+name+warning);
   };
   if(bgm&&(allowHcaDecoder||!source.toLowerCase().endsWith('.hca'))){
    await playSceneSound(bgm,'bgm',data,{current,commit:()=>commit(true)});
   }else commit(false);
  }catch(error){
   if(current())notice(error.message,true);
  }finally{
   if(core.preview_route_pending(request))core.preview_route_cancel();
  }
 }
 function returnToEditedPreview(){
  previewClock?.preview_route_cancel();setPreviewDocument(null);
 }
 function previewHit(event,followPress=false){
  const p=toCanvas(event,false),{entries,assignments}=previewSnapshot();
  const candidates=entries.map(ent=>{
   const parent=assignments.get(ent.key);
   let scroll=null;
   if(parent){
    const [name,record]=parent,g=scrollDrawRecord(name,record);
    if(!g||!['px','py','width','height'].every(key=>Number.isFinite(g[key])))return null;
    const offset=groupOffsets.get(name)||{x:0,y:0};
    scroll=[[g.px,g.py],[g.width,g.height],[Boolean(g.scroll_x),Boolean(g.scroll_y)],[offset.x,offset.y]];
   }
   const active=ent.group==='toggle button'?(toggleStates.has(ent.key)?toggleStates.get(ent.key):ent.item.default==='on'):false;
   const bounds=sourceBounds(ent,imageFor(ent,active));
   const {px,py,sx,sy,r,flipX,flipY}=spritePlacement(ent);
   return [[px,py,sx,sy,r],[flipX,flipY],bounds,scroll];
  });
  const core=clock();
  const points=[[p.x,p.y]];
  if(followPress){
   for(const sample of event.getCoalescedEvents?.()??[]){
    const point=toCanvas(sample,false,event.currentTarget);
    points.push([point.x,point.y]);
   }
  }
  writePreviewLayoutInput(core,JSON.stringify([candidates,points]));
  return entries[core.preview_sprite_pick_path()]??null;
 }
 function previewScrollGroupAt(event){
  const p=toCanvas(event,false),groups=Object.entries(previewScrollGroups());
  if(!groups.length)return null;
  const {visibleGroups}=previewSnapshot(),core=clock();
  writePreviewLayoutInput(core,JSON.stringify(groups.map(([name,group])=>
   [visibleGroups.has(name),group?.px,group?.py,group?.width,group?.height])));
  return groups[core.scroll_pick(p.x,p.y)]?.[0]??null;
 }
 function scrollContent(name){
  const g=previewScrollGroups()[name],core=scrollGeometry(g);if(!core)return null;
  // Include toggle "show" event assets: they are first-class scroll members in
  // the legacy editor, although they are nested inside a toggle's JSON events.
  const members=(previewDocument?previewLayers:drawnEntries(previewRoots())).filter(entry=>g.members?.includes(entry.ref));
  for(const entry of members){
   const bounds=sourceBounds(entry,imageFor(entry));
   spriteCore(spritePlacement(entry)).scroll_content_sprite(...bounds);
   for(const [x,y] of attachedTextCorners(entry))core.scroll_content_point(x,y);
  }
  return core;
 }
 function scrollLimits(name){
  const core=scrollContent(name);if(!core)return {x:[0,0],y:[0,0]};
  return {x:[core.scroll_limit(0,0),core.scroll_limit(0,1)],
   y:[core.scroll_limit(1,0),core.scroll_limit(1,1)]};
 }
 function applyScroll(name){
  const core=scrollContent(name);if(!core)return;
  const previous=groupOffsets.get(name)||{x:0,y:0};
  if(!core.scroll_apply_wheel(previous.x,previous.y))return;
  groupOffsets.set(name,{x:core.scroll_wheel_position(0),y:core.scroll_wheel_position(1)});drawSoon();
 }
 function switchPreviewToggle(entry){
  const group=entry.item.group;
  const members=group?previewRoots().filter(other=>other.group==='toggle button'&&other.item.group===group):[entry];
  const selected=members.findIndex(other=>other.key===entry.key);
  const core=clock();
  core.toggle_start();
  for(const member of members)core.toggle_member(Number(toggleIsOn(member)));
  if(!core.toggle_propose(selected,Number(Boolean(group))))return;
  members.forEach((member,index)=>toggleStates.set(member.key,Boolean(core.toggle_value(index))));
  playAttachedEffect(entry.item);drawSoon();
 }
 function previewPressedKey(){
  const core=clock(),length=core.preview_pressed_key_len(version);
  return length?new TextDecoder().decode(new Uint8Array(core.memory.buffer,core.preview_pressed_key_data(version),length)):null;
 }
 function drawCanvas(key,editor){const canvas=el(key);if(!canvas||!state.doc)return;
  const d=editor?state.doc.data:previewData(),ctx=canvasContext(canvas);if(!ctx)return;
  ctx.save();if(editor){
   const core=setupEditorCamera(true);
   ctx.transform(...Array.from({length:6},(_,index)=>core.editor_camera_value(index)));
  }
  if(editor||!previewDocument||previewBackdrop)drawBackdrop(ctx,d);
  if(editor&&showGrid)drawGrid(ctx);
  const preview=editor?null:previewSnapshot();
  const pressedKey=editor?null:previewPressedKey();
  const entries=editor?normalized():null;
  const previewEntries=editor?(editorPreviewSync&&!previewDocument?previewSnapshot(entries).entries:entries):preview.entries;
  let selectionGeometry=null;
  for(const e of previewEntries){if(editor&&visible.has(e.key))continue;
   const assigned=preview?.assignments.get(e.key);if(assigned&&!preview.visibleGroups.has(assigned[0]))continue;
   const active=!editor&&(e.group==='button'?pressedKey===e.key:e.group==='toggle button'?toggleIsOn(e):false);
   ctx.save();
   if(assigned&&!scrollGeometry(scrollDrawRecord(...assigned))?.scroll_has_clip()){ctx.restore();continue;}
   const scroll=assigned?(groupOffsets.get(assigned[0])||{x:0,y:0}):null;
   const g=drawImageEntry(ctx,e,active,scroll);ctx.restore();
   if(editor){
    if(e.key===selected&&selectedKeys.size===1)selectionGeometry=g;
    else {ctx.strokeStyle=selectedKeys.has(e.key)?'#ffbd63':'#568aa4';ctx.lineWidth=selectedKeys.has(e.key)?3:1;polygon(ctx,corners(g));ctx.stroke();}
   }
  }
  if(editor&&selectionGeometry){
   const g=selectionGeometry,h=editHandles(g);
   ctx.save();ctx.strokeStyle='#ffbd63';ctx.fillStyle='#ffbd63';ctx.lineWidth=3;
   polygon(ctx,h.corners);ctx.stroke();
   h.corners.forEach(([x,y])=>ctx.fillRect(x-7,y-7,14,14));
   ctx.beginPath();ctx.moveTo(...h.top);ctx.lineTo(...h.rotation);ctx.stroke();
   ctx.beginPath();ctx.arc(...h.rotation,11,0,Math.PI*2);
   ctx.fillStyle='#162b3e';ctx.fill();ctx.stroke();ctx.restore();
  }
  if(editor&&snapGuides.length){ctx.save();ctx.strokeStyle='#ffd175';ctx.setLineDash([7,6]);ctx.lineWidth=1.5;
   for(const guide of snapGuides){ctx.beginPath();if(guide.axis==='x'){ctx.moveTo(W/2+guide.value,0);ctx.lineTo(W/2+guide.value,H)}
    else{ctx.moveTo(0,H/2-guide.value);ctx.lineTo(W,H/2-guide.value)}ctx.stroke()}ctx.restore()}
  if(editor)drawScrollOverlays(ctx);
  if(editor&&marquee){
   const x=Math.min(marquee.start.x,marquee.end.x),y=Math.min(marquee.start.y,marquee.end.y);
   ctx.save();ctx.fillStyle='#76b8f12c';ctx.strokeStyle='#7dc6fe';ctx.lineWidth=2;
   ctx.setLineDash([9,6]);ctx.fillRect(x,y,Math.abs(marquee.start.x-marquee.end.x),Math.abs(marquee.start.y-marquee.end.y));
   ctx.strokeRect(x,y,Math.abs(marquee.start.x-marquee.end.x),Math.abs(marquee.start.y-marquee.end.y));ctx.restore();
  }
  ctx.restore();
  if(editor){const label=el('coordinates');if(label)label.textContent=`${W} × ${H} · 中心 (0, 0) · X右/Y上${Object.keys(scrollGroups()).length?" · スクロール枠：移動ラベルをドラッグ":""}`;}
 }
 function drawSoon(previewOnly=false){
  if(!previewOnly)drawEditorPending=true;
  if(renderPending)return;
  renderPending=true;requestAnimationFrame(()=>{
  renderPending=false;
  pruneTextRasters();
  if(drawEditorPending)drawCanvas('edit',true);
  drawEditorPending=false;
  drawCanvas('preview',false);
  if(textEditorView)textEditorView.refresh();
  const errors=[...imageCache.values(),...textRasterCache.values()].filter(x=>x.status==='error');
  const validation=(state.doc?.findings||[]).filter(x=>x.severity==='error');
  const diagnostic=el('diagnostic');if(diagnostic)diagnostic.textContent=`診断の詳細（${(state.doc?.findings||[]).length+errors.length}件）`;
  const msg=el('message');if(msg)msg.textContent=errors.length
   ?`画像・テキストを表示できません（${errors.length}件）：${errors[0].reason}`
   :validation.length?`検証エラー：${validation.slice(0,2).map(x=>x.message).join(' / ')}`:'';
 })} 
 function setupEditorCamera(editor){
  const core=clock();
  core.editor_camera(editor?zoom:1,editor?pan.x:0,editor?pan.y:0);
  return core;
 }
 function toCanvas(e,editor=true,canvas=e.currentTarget){
  const r=canvas.getBoundingClientRect(),core=setupEditorCamera(editor);
  core.editor_client_pointer(e.clientX,e.clientY,r.left,r.top,r.width,r.height);
  const [x,y,wx,wy]=Array.from({length:4},(_,index)=>core.editor_pointer_value(index));
  return {x,y,wx,wy};
 }
 function hitTest(e){
  const p=toCanvas(e),entries=normalized();
  for(const ent of entries.slice().reverse()){
   if(!visible.has(ent.key)&&(localHit(ent,p,imageFor(ent),5/Math.max(.25,zoom))||attachedTextHit(ent,p)))return ent;
  }
  return null;
 }
 function updateSelection(keys,primary=''){
  endNudge();selectionInitialized=true;selectedKeys=new Set(keys);
  selected=selectedKeys.has(primary)?primary:[...selectedKeys].at(-1)||'';
  state.sceneSelected=selected;drawSoon();updateLayerSelection();drawInspector();
 }
 function focusSelection(key,append=false){
  if(key&&!readEntries().some(e=>e.key===key))return;
  const keys=append?new Set(selectedKeys):new Set();
  if(key){if(append&&keys.has(key))keys.delete(key);else keys.add(key);}
  layerSelectionAnchor=key||null;updateSelection(keys,key);
 }
 function layerKeys(){return [...(el('layers')?.querySelectorAll('[data-pick]')||[])].map(node=>node.dataset.pick);}
 function pickLayer(key,event){
  if(event.shiftKey){
   const keys=layerKeys(),anchor=keys.indexOf(layerSelectionAnchor),index=keys.indexOf(key);
   if(anchor>=0&&index>=0){
    const range=keys.slice(Math.min(anchor,index),Math.max(anchor,index)+1);
    updateSelection(event.ctrlKey||event.metaKey?new Set([...selectedKeys,...range]):range,key);return;
   }
  }
  focusSelection(key,event.ctrlKey||event.metaKey);
 }
 function selectableLayerKeys(){return searchText.trim()?layerKeys():readEntries().map(e=>e.key);}
 function selectListed(){const keys=selectableLayerKeys(),shown=layerKeys();layerSelectionAnchor=shown[0]||null;updateSelection(keys,shown.at(-1)||keys.at(-1));if(keys.length){const row=[...el('layers').querySelectorAll('[data-pick]')].find(node=>node.dataset.pick===selected);(row||el('edit')).focus({preventScroll:true});}}
 function clearSelection(){layerSelectionAnchor=null;updateSelection([]);}
 function selectedEntries(){return normalized().filter(e=>selectedKeys.has(e.key));}
 function selectedText(){const selection=window.getSelection();return selection&&!selection.isCollapsed&&selection.toString().length>0;}
 async function copySceneText(value){
  if(!value)return;
  const active=document.activeElement;
  // WebView may not expose navigator.clipboard on local/opaque origins.
  let copied=false;
  try{if(navigator.clipboard?.writeText){await navigator.clipboard.writeText(value);copied=true;}}catch(_error){}
  if(!copied){
   const helper=document.createElement('textarea');helper.value=value;helper.readOnly=true;
   helper.style.cssText='position:fixed;left:-9999px;top:0';document.body.append(helper);
   try{helper.select();copied=document.execCommand('copy');}catch(_error){}finally{helper.remove();if(active?.isConnected)active.focus({preventScroll:true});}
  }
  if(copied){notice('文字列をクリップボードにコピーしました。');return;}
  modal('文字列をコピー',`<p>クリップボードへの直接コピーが許可されていません。選択済みの文字列をCtrl+Cでコピーしてください。</p><textarea id="scene-copy-text" class="json-source" readonly autofocus>${esc(value)}</textarea>`,null,'閉じる');
  $('#scene-copy-text').select();
 }
 function copySelectionText(kind='name'){
  const entries=selectedEntries();if(!entries.length)return;
  return copySceneText(entries.map(e=>kind==='ref'?e.ref:e.name).join('\n'));
 }
 function sourceDetails(entry){
  const r=entry.item,states=STATE_NAMES[entry.group];
  const parts=states?states.flatMap(key=>{const spec=r.state?.[key];return spec?.repeat?[[STATE_LABELS[key]+(spec.edge_layout?.mode==='separate'?' 左端':' 端'),spec],...(spec.edge_layout?.mode==='separate'?[[STATE_LABELS[key]+' 右端',spec.edge_layout.right]]:[]),[STATE_LABELS[key]+' 反復',spec.repeat]]:[[STATE_LABELS[key],spec]];}):[['素材',r]];
  return parts.flatMap(([label,spec])=>{
   if(!spec)return [];
   const rows=[];
   if(spec.source?.plist)rows.push([label+' plist',spec.source.plist],[label+' スプライトキー',spec.source.sprite]);
   else if(spec.file)rows.push([label+' パス',spec.file]);
   if(spec.key!==undefined)rows.push([label+' モーションキー',spec.key]);
   return rows.filter(([,value])=>value!==undefined&&value!==null).map(([label,value])=>[label,String(value)]);
  }).concat(attachedTexts(entry).flatMap((label,index)=>typeof label?.font==='string'&&label.font?[[`テキスト ${index+1} フォント`,label.font]]:[]));
 }
 function copySources(entry){return copySceneText(sourceDetails(entry).map(([label,value])=>`${label}: ${value}`).join('\n'));}
 function mutate(fn,{full=true}={}){endNudge();changeDoc(fn);if(full)render();else {updateToolbar();drawSoon();drawLayers();drawInspector()}}
 function updateDraftStatus(){
  const control=el('draft-review');if(!control)return;
  const draft=state.pendingSceneDraft;
  control.hidden=!draft;
  if(draft){
   const count=compareDraftDocuments(state.doc.original,draft.data).total;
   const modified=draft.source_sha256!==state.doc.hash;
   control.textContent=`下書きあり（保存済みと${count}項目の差分${modified?'・元ファイル変更あり':''}）`;
   control.title=`下書き保存日時: ${draft.saved_at||'不明'}。差分と削除操作を確認します。`;
  }
 }
 function updateToolbar(){updateAudioControls();const filename=el('filename');if(filename&&state.doc)filename.textContent='保存先: '+sceneFilePath(state.doc.data.scene||'');const dirty=el('save-status');if(dirty){dirty.textContent=state.dirty?'未保存':'保存済み';dirty.className=state.dirty?'badge warn':'badge ok'}const s=document.querySelector('[data-action=doc-save]');if(s)s.disabled=!state.dirty;const undo=document.querySelector('[data-action=doc-undo]'),redo=document.querySelector('[data-action=doc-redo]');if(undo)undo.disabled=!state.history.length;if(redo)redo.disabled=!state.future.length;updateDraftStatus()}
 function groupData(d,group){const a=d.assets;return group==='animation'?(a.animation??={}):((a.ui??={})[group]??={})}
 function orderMove(direction){
  const entries=normalized(),index=entries.findIndex(x=>x.key===selected),target=entries[index+direction];
  if(index>=0&&target)return reorderLayer(selected,target.key,{full:true});
 }
 // Operate on a cloned document, preserving all surviving asset references.
 function rewriteAssetReferences(doc,transform){
  for(const key of ['asset_order','critical','prefetch'])if(Array.isArray(doc[key]))doc[key]=doc[key].map(transform).filter(ref=>ref!==null);
  for(const scroll of Object.values(doc.scroll_groups||{}))if(Array.isArray(scroll.members))scroll.members=scroll.members.map(transform).filter(ref=>ref!==null);
  rewriteTargetEvents(readEntries(doc).map(entry=>entry.item),transform);
 }
 function rewriteTargetEvents(items,transform){
  const pending=[...items];
  while(pending.length){
   const item=pending.pop();if(!Array.isArray(item?.events))continue;
   item.events=item.events.filter(event=>{
    if(TARGET_EVENTS.has(event?.type)){const next=transform(event.target);if(next===null)return false;event.target=next;}
    if(event?.type==='show'&&event.asset?.data)pending.push(event.asset.data);
    return true;
   });
  }
 }
 function preserveSceneRegistryOrder(original,updated,rename){
  // The editor uses registry order as a tie-breaker when repairing toggle defaults.
  const reorder=(previous,next,kind)=>{
   const names=Object.keys(previous??{}).map(name=>
    rename?.kind===kind&&typeof rename.replacement==='string'&&name===rename.previous?rename.replacement:name);
   return Object.fromEntries([...new Set([...names,...Object.keys(next)])]
    .filter(name=>Object.hasOwn(next,name)).map(name=>[name,next[name]]));
  };
  for(const kind of ['bgm','se','background','animation'])
   updated.assets[kind]=reorder(original.assets[kind],updated.assets[kind],kind);
  for(const kind of Object.keys(updated.assets.ui))
   updated.assets.ui[kind]=reorder(original.assets.ui[kind],updated.assets.ui[kind],kind);
  if(updated.scroll_groups)updated.scroll_groups=reorder(original.scroll_groups,updated.scroll_groups,'scroll_groups');
  return updated;
 }
 async function renameDocument(doc,entry,name){
  const ref=entry.ref.slice(0,entry.ref.length-entry.name.length)+name;
  const next=clone(doc),items=groupData(next,entry.group);
  // Retain implicit drawing order even if asset_order was omitted/partial.
  next.asset_order=readEntries(next).map(e=>e.ref);
  if(next.version===2){
   const renamed=await api('/api/scene/rename-asset',{source:entry.ref,name,document:next},{quiet:true});
   if(renamed)return preserveSceneRegistryOrder(doc,renamed,{kind:entry.group,previous:entry.name,replacement:name});
  }
  const references=new Set();
  rewriteAssetReferences(next,old=>{references.add(old);return old;});
  const slots=[...references];
  const changed=await api('/api/scene/rename-references',{
   source:entry.ref,name,assets:drawnEntries(readEntries(next)).map(e=>e.ref),references:slots
  },{quiet:true});
  const renamed=new Set(changed.map(index=>slots[index]));
  Object.defineProperty(items,name,{value:items[entry.name],enumerable:true,configurable:true,writable:true});delete items[entry.name];
  rewriteAssetReferences(next,old=>renamed.has(old)?ref:old);
  return next;
 }
 function renameAsset(entry=normalized().find(e=>e.key===selected)){
  if(!entry||selectedKeys.size!==1)return;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  askText('配置要素の名前を変更','新しい名前',entry.name,async name=>{
   if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中のシーンが変更されました。名前変更を開き直してください。');
   if(name===entry.name)return true;
   if(!validateAssetName(name))throw Error('名前は1～128文字の英数字・_・-・.を指定してください。');
   const newKey=entry.group+'/'+name,dialogInput=$('#modal-value');
   const next=await renameDocument(doc.data,entry,name);
   if(!dialogInput.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中のシーンが変更されました。名前変更を開き直してください。');
   endNudge();changeDoc(raw=>{Object.keys(raw).forEach(key=>delete raw[key]);Object.assign(raw,next);});
   // Preview keys contain the root name for every nested show asset.
   const renamedKey=key=>key===entry.key||key.startsWith(entry.key+':show:')?newKey+key.slice(entry.key.length):key;
   visible=new Set([...visible].map(renamedKey));pausedAnimations=new Set([...pausedAnimations].map(renamedKey));
   toggleStates=new Map([...toggleStates].map(([key,value])=>[renamedKey(key),value]));
   togglePreviewConfig=new Map([...togglePreviewConfig].map(([key,value])=>[renamedKey(key),value]));
   animationEpoch=new Map([...animationEpoch].map(([key,value])=>[renamedKey(key),value]));
   clearPreviewPress();selected=newKey;selectedKeys=new Set([newKey]);layerSelectionAnchor=newKey;state.sceneSelected=newKey;
   updateToolbar();drawLayers();drawInspector();drawSoon();
   $('#modal-host').returnFocus=[...el('layers').querySelectorAll('[data-pick]')].find(node=>node.dataset.pick===newKey)||el('edit');
   notice(`${entry.name} → ${name} に変更しました。`);return true;
  });
  $('#modal-value').select();
 }
 async function planDeletion(doc,entries){
  const next=clone(doc);
  const keys=new Set(entries.map(e=>e.key));
  const ordered=drawnEntries(readEntries(next));
  if(next.version===2){
   const selected=new Set(entries.map(entry=>entry.ref)),initialChoices=Object.create(null);
   for(const [name,item] of Object.entries(next.assets?.ui?.['toggle button']??{})){
    if(item?.group&&!selected.has('ui.toggle button.'+name)&&!Object.hasOwn(initialChoices,item.group))
     initialChoices[item.group]=name;
   }
   next.asset_order=ordered.filter(entry=>!entry.eventChild).map(entry=>entry.ref);
   const updated=await api('/api/scene/delete-assets',{
    document:next,selected:[...selected],initial_choices:initialChoices
   },{quiet:true});
   if(updated){
    const remaining=new Set(drawnEntries(readEntries(updated)).map(entry=>entry.ref));
    return {next:preserveSceneRegistryOrder(doc,updated),removedKeys:new Set(ordered.filter(entry=>!remaining.has(entry.ref)).map(entry=>entry.key))};
   }
  }
  const indexByKey=new Map(ordered.map((entry,index)=>[entry.key,index]));
  const [removedIndices,unlink]=await api('/api/scene/delete-plan',{
   entries:ordered.map(entry=>[entry.ref,entry.eventChild?indexByKey.get(entry.ownerKey):null,keys.has(entry.key)])
  },{quiet:true});
  const removed=new Set(removedIndices);
  const removedKeys=new Set(removedIndices.map(index=>ordered[index].key));
  const removedRefs=new Set(unlink.map(index=>ordered[index].ref));
  const remaining=ordered.filter((_,index)=>!removed.has(index));
  next.asset_order=remaining.filter(entry=>!entry.eventChild).map(entry=>entry.ref);
  remaining.forEach((e,index)=>{if(e.eventChild)e.eventAsset.layer=index;});
  for(const entry of entries)delete groupData(next,entry.group)[entry.name];
  rewriteAssetReferences(next,ref=>removedRefs.has(ref)?null:ref);
  const affected=new Set(entries.filter(e=>e.group==='toggle button'&&e.item.group).map(e=>e.item.group));
  for(const group of affected)repairConvertedToggleGroup(next,group);
  return {next,removedKeys};
 }
 let deletePending=false;
 async function deleteAsset(){
  const entries=selectedEntries();if(!entries.length||deletePending)return;
  const doc=state.doc,baseline=JSON.stringify(doc.data),selection=JSON.stringify([...selectedKeys]);
  const dialog=$('#modal-host').firstElementChild;
  deletePending=true;
  let plan;
  try{plan=await planDeletion(doc.data,entries);}
  catch(error){notice(error.message,true);return;}
  finally{deletePending=false;}
  if(state.doc!==doc||JSON.stringify(doc.data)!==baseline||JSON.stringify([...selectedKeys])!==selection||$('#modal-host').firstElementChild!==dialog)return;
  const {next,removedKeys}=plan;
  const childCount=removedKeys.size-entries.length;
  const names=entries.map(e=>e.ref).join('\n');
  modal('配置要素を削除',`<p>選択した${entries.length}件${childCount?`（付随する追加表示要素 ${childCount}件を含め合計${removedKeys.size}件）`:''}を削除します。関連参照も整理します。元画像は変更されません。</p><textarea class="scene-delete-targets" readonly aria-label="削除対象">${esc(names)}</textarea>`,()=>{
   if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中のシーンが変更されました。削除対象を選択し直してください。');
   endNudge();changeDoc(raw=>{Object.keys(raw).forEach(key=>delete raw[key]);Object.assign(raw,next);});
   for(const key of removedKeys){visible.delete(key);pausedAnimations.delete(key);animationEpoch.delete(key);}
   // Event indices and exclusive toggle defaults can change after deletion.
   toggleStates.clear();clearPreviewPress();groupVisibility.clear();
   selectedKeys.clear();selected='';layerSelectionAnchor=null;selectionInitialized=true;state.sceneSelected='';
   updateToolbar();drawLayers();drawInspector();drawSoon();$('#modal-host').returnFocus=el('edit');
   notice(`${entries.length}件の配置要素を削除しました。`);return true;
  },'削除');
 }
 // Type changes are transactions: keep the original visual references and rewrite
 // typed asset references in place rather than deleting/recreating the element.
 function conversionOptions(entry){
  if(entry.group==='image')return [['button','画像からボタンへ変更'],['toggle button','画像からトグルへ変更'],['window','画像からスライス画像へ変換']];
  if(entry.group==='button'&&Object.hasOwn(entry.item,'repeat_width'))return [];
  if(entry.group==='button')return [['toggle button','トグルボタンへ変更'],['image','画像へ変更（状態を選択）']];
  if(entry.group==='toggle button')return [['button','ボタンへ変更'],['image','画像へ変更（状態を選択）']];
  return [];
 }
 function visualReference(item){
  const ref={};
  for(const key of ['file','uv','source'])if(Object.hasOwn(item,key))ref[key]=clone(item[key]);
  if(!ref.file&&!ref.source)throw Error('変換元の素材参照がありません。');
  return ref;
 }
 async function planVisualConversion(doc,entry,destination,variant,window){
  const initialChoices=Object.create(null);
  if(entry.group==='toggle button'&&entry.item.group){
   const survivors=Object.entries(doc.assets.ui['toggle button']).filter(([name,item])=>
    name!==entry.name&&item.group===entry.item.group);
   if(survivors.length)initialChoices[entry.item.group]=survivors[0][0];
  }
  return api('/api/scene/convert-root',{document:sceneEditProjection(doc),
   source:entry.ref,destination,state:variant??null,initial_choices:initialChoices,window},{quiet:true});
 }
 function repairConvertedToggleGroup(doc,group){
  if(!group)return [];
  const members=Object.entries(doc.assets.ui['toggle button']||{}).filter(([,item])=>item.group===group);
  if(members.length===1)delete members[0][1].group;
  else if(members.length>1){
   const active=members.find(([,item])=>item.default==='on')||members[0];
   for(const member of members)member[1].default=member===active?'on':'off';
  }
  return members.map(([name])=>'toggle button/'+name);
 }
 function conversionLayers(entry,destination,doc){
  const layers=drawnEntries(readEntries(doc));
  const removesChildren=entry.group==='toggle button'&&destination!=='toggle button';
  const removed=removesChildren?layers.filter(e=>e.eventChild&&e.key.startsWith(entry.key+':show:')):[];
  const removedKeys=new Set(removed.map(e=>e.key));
  const remaining=layers.filter(e=>!removedKeys.has(e.key));
  const newRef='ui.'+destination+'.'+entry.name;
  return {removed,conflict:remaining.some(e=>e.ref===newRef)};
 }
 function commitConversion(entry,destination,item,document,baseline,plan){
  if(state.doc!==document||JSON.stringify(document.data)!==baseline)throw Error('編集中のシーンが変更されました。変換を開き直してください。');
  const d=clone(document.data),newRef='ui.'+destination+'.'+entry.name,newKey=destination+'/'+entry.name;
  const {removed}=conversionLayers(entry,destination,d);
  for(const kind of ['image','button','toggle button','window'])d.assets.ui[kind]=plan.assets.ui[kind];
  for(const key of ['asset_order','critical','prefetch'])d[key]=plan[key];
  if(d.scroll_groups||Object.keys(plan.scroll_groups).length)d.scroll_groups=plan.scroll_groups;
  if(item)groupData(d,destination)[entry.name]=clone(item);
  const affected=entry.group==='toggle button'&&entry.item.group?
   Object.keys(d.assets.ui['toggle button']).filter(name=>
    document.data.assets.ui['toggle button'][name]?.group===entry.item.group).map(name=>'toggle button/'+name):[];
  changeDoc(raw=>{Object.keys(raw).forEach(key=>delete raw[key]);Object.assign(raw,d);});
  const wasHidden=visible.delete(entry.key);if(wasHidden)visible.add(newKey);
  for(const key of [entry.key,newKey,...affected])toggleStates.delete(key);
  if(removed.length){
   // Nested preview keys contain event indices; removal may shift them.
   for(const key of [...toggleStates.keys()])if(key.includes(':show:'))toggleStates.delete(key);
  }
  for(const event of entry.item.events||[])if(event.group)groupVisibility.delete(event.group);
  clearPreviewPress();selected=newKey;selectedKeys=new Set([newKey]);state.sceneSelected=selected;
  render();notice(`${entry.name} を${LABELS[destination]}へ変更しました。`);
  return true;
 }
 async function convertAsset(entry,destination){
  const document=state.doc,baseline=JSON.stringify(document.data);
  if(conversionLayers(entry,destination,document.data).conflict){
   modal('種別を変更できません',`<p>${esc(LABELS[destination])}に同名の要素「${esc(entry.name)}」があります。既存要素は上書きしません。</p>`,null,'閉じる');return;
  }
  const item=entry.item,losses=[];
  if(entry.group==='image'&&item.isometric)losses.push('等角座標設定（現在のX・Yは維持）');
  if(destination==='image'){
   if(item.se)losses.push('操作時SE');
   if(item.events?.length)losses.push(`イベント ${item.events.length}件（追加表示アセットを含む）`);
  }else if(entry.group==='button'){
   const removed=(item.events||[]).filter(event=>event.type!=='show_scroll_group').length;
   if(removed)losses.push(`トグルに非対応のスクロールイベント ${removed}件`);
  }else if(entry.group==='toggle button'&&item.events?.length)losses.push(`トグル専用イベント ${item.events.length}件（追加表示アセットを含む）`);
  if(item.transition)losses.push('シーン遷移');
  if(entry.group==='button'&&Object.hasOwn(item,'press_scale'))losses.push('押下時の縮小設定');
  if(conversionLayers(entry,destination,document.data).removed.length)losses.push('削除される追加表示アセットへの参照（他のアセットの描画順は維持）');
  if(entry.group==='toggle button'&&destination!=='toggle button'){
   losses.push('トグルの初期状態');
   if(item.group)losses.push(`排他グループ「${item.group}」からの離脱（残りの初期ONを修復）`);
  }
  const description=`<p><strong>${esc(entry.name)}</strong>：${esc(LABELS[entry.group])} → ${esc(LABELS[destination])}</p><p class="muted">名前、配置座標、倍率、回転、反転、描画順、スクロール所属、読み込み指定を維持します。元の素材ファイルは変更しません。</p>`+
   (losses.length?`<div class="panel"><strong>変換に伴い解除される設定</strong><ul>${losses.map(text=>`<li>${esc(text)}</li>`).join('')}</ul></div>`:'');
  if(entry.group==='image'&&destination==='window'){
   if(item.source||!item.file){modal('スライス画像へ変換できません','<p>スライス画像は通常画像・UVに対応しています。plist素材は通常画像に差し替えてから変換してください。</p>',null,'閉じる');return;}
   return editWindowSlices(entry,{description,baseline,onApply:async record=>{
    const plan=await planVisualConversion(document.data,entry,destination,null,record);
    return commitConversion(entry,destination,null,document,baseline,plan);
   }});
  }
  if(entry.group==='image'){
   const plan=await planVisualConversion(document.data,entry,destination);
   if(state.doc!==document||JSON.stringify(document.data)!==baseline)return;
   const proposed=plan.assets.ui[destination][entry.name];
   const draft={...entry,group:destination,item:proposed};
   return openSourceEditor({entry:draft,description,onApply:record=>commitConversion(entry,destination,record,document,baseline,plan)});
  }
  const variants=STATE_NAMES[entry.group];
  const selection=destination==='image'?`<div class="field"><label for="scene-convert-state">画像として残す状態</label><select id="scene-convert-state">${variants.map(key=>`<option value="${esc(key)}">${esc(STATE_LABELS[key])}</option>`).join('')}</select></div><div class="scene-source-preview"><img id="scene-convert-preview" alt="変換後の画像"><span id="scene-convert-preview-status" role="status"></span></div>`:
   `<p>${esc(STATE_LABELS[variants[0]])} → ${esc(STATE_LABELS[STATE_NAMES[destination][0]])} ／ ${esc(STATE_LABELS[variants[1]])} → ${esc(STATE_LABELS[STATE_NAMES[destination][1]])}</p>`;
  modal('要素の種別を変更',description+selection,async host=>{
   const variant=host.querySelector('#scene-convert-state')?.value;
   const plan=await planVisualConversion(document.data,entry,destination,variant);
   return commitConversion(entry,destination,null,document,baseline,plan);
  },'変換');
  if(destination==='image'){
   const selector=$('#scene-convert-state'),preview=$('#scene-convert-preview'),status=$('#scene-convert-preview-status');
   let request=0;
   const update=async()=>{
    const ticket=++request;preview.removeAttribute('src');status.textContent='読み込み中…';
    try{const result=await api('/api/scene/image',{group:'image',entry:visualReference(item.state[selector.value])},{quiet:true});
     if(ticket!==request||!selector.isConnected)return;preview.src=result.image;status.textContent=`${result.width} × ${result.height} px`;
    }catch(error){if(ticket===request&&selector.isConnected)status.textContent=error.message;}
   };
   selector.onchange=()=>void update();void update();
  }
 }
 function sceneEditProjection(doc){
  const assets=clone(doc.assets);
  for(const kind of ['bgm','se','background','animation'])assets[kind]??={};
  for(const kind of ['image','button','toggle button','window'])(assets.ui??={})[kind]??={};
  return {version:doc.version,scene:doc.scene,assets,asset_order:readEntries(doc).map(item=>item.ref),
   critical:doc.critical??[],prefetch:doc.prefetch??[],scroll_groups:clone(doc.scroll_groups??{})};
 }
 async function planDuplicate(doc,entry,name,children){
  const projection=sceneEditProjection(doc),source=groupData(projection,entry.group)[entry.name];
  for(const key of ['px','py','sx','sy','rotate'])
   source[key]=value(entry,key,key==='sx'||key==='sy'?1:0);
  return api('/api/scene/duplicate-root',{document:projection,source:entry.ref,name,children},{quiet:true});
 }
 function applyCopiedScrollMembers(document,plan){
  for(const [group,record] of Object.entries(document.scroll_groups??{})){
   const members=plan.scroll_groups?.[group]?.members;
   if(Array.isArray(members))record.members=members;
  }
 }
 function duplicateAsset(){
  const entries=normalized(),entry=entries.find(e=>e.key===selected);if(!entry)return;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const children=drawnEntries(entries).filter(child=>child.eventChild&&child.key.startsWith(entry.key+':show:'));
  const submit=async(name,names)=>{
   if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)return false;
   if(![name,...names].every(value=>/^[\p{L}\p{N}_.-]{1,128}$/u.test(value))){
    notice('使用できない名前が含まれています。',true);return false;
   }
   const childNames=Object.fromEntries(children.map((child,index)=>[child.ref,names[index]]));
   const plan=await planDuplicate(doc.data,entry,name,childNames);
   if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)return false;
   mutate(d=>{
    d.asset_order=plan.asset_order;
    groupData(d,entry.group)[name]=plan.record;
    applyCopiedScrollMembers(d,plan);
   },{full:false});
   focusSelection(entry.group+'/'+name);return true;
  };
  if(!children.length){askText('要素を複製','新しい名前',entry.name+'_copy',name=>submit(name,[]));return;}
  const fields=children.map((child,index)=>field('duplicate-child-'+index,child.ref,child.name+'_copy')).join('');
  modal('要素を複製',field('duplicate-root','新しい名前',entry.name+'_copy','text','autofocus')+fields,host=>
   submit($('#duplicate-root',host).value.trim(),
    children.map((_,index)=>$('#duplicate-child-'+index,host).value.trim())),'複製');
 }
 function copyAsset(){
  const roots=normalized().filter(entry=>selectedKeys.has(entry.key));
  if(!roots.length){notice('コピーする配置要素を選択してください。',true);return false;}
  // Clipboard geometry is independent of the document's filename policy.
  const snapshot={...sceneEditProjection(state.doc.data),scene:'clipboard'};
  const entries=drawnEntries(readEntries(snapshot));
  const copied=entries.filter(entry=>roots.some(root=>entry.key===root.key||entry.key.startsWith(root.key+':show:')));
  for(const root of roots){
   const record=groupData(snapshot,root.group)[root.name];
   for(const key of ['px','py','sx','sy','rotate'])
    record[key]=value(root,key,key==='sx'||key==='sy'?1:0);
  }
  assetClipboard={snapshot,roots,entries:copied};
  pasteCount=0;notice(`${roots.length}件の要素をコピーしました。`);return true;
 }
 async function pasteAsset(){
  const clipboard=assetClipboard;
  if(!clipboard){notice('先に配置要素をコピーしてください。',true);return false;}
  const doc=state.doc,baseline=JSON.stringify(doc.data),step=pasteCount+1;
  const projection={...sceneEditProjection(doc.data),scene:'clipboard'};
  const existing=new Set(drawnEntries(readEntries(projection)).map(entry=>entry.ref));
  const taken=new Set(existing),assigned=new Map();
  for(const entry of clipboard.entries){
   const prefix=entry.ref.slice(0,entry.ref.length-entry.name.length);
   let index=2,name,ref;
   do{name=`${entry.name}_${index++}`;ref=prefix+name;}while(taken.has(ref)&&index<=10001);
   if(taken.has(ref))throw Error('要素名の上限に達しました。');
   taken.add(ref);
   assigned.set(entry.ref,{group:entry.group,name,ref});
  }
  const plan=await api('/api/scene/paste-roots',{document:projection,snapshot:clipboard.snapshot,
   roots:clipboard.roots.map(entry=>entry.ref),
   names:Object.fromEntries([...assigned].map(([ref,item])=>[ref,item.name])),
   offset:[step*32,-step*32]},{quiet:true});
  if(state.doc!==doc||JSON.stringify(doc.data)!==baseline||assetClipboard!==clipboard||pasteCount!==step-1)return false;
  const targets=clipboard.roots.map(entry=>assigned.get(entry.ref));
  // One paste creates all members as a single Undo/Redo transaction.
  mutate(d=>{
   for(const target of targets){
    const record=groupData(plan,target.group)[target.name];
    groupData(d,target.group)[target.name]=record;
   }
   d.asset_order=plan.asset_order;
   applyCopiedScrollMembers(d,plan);
  },{full:false});
  pasteCount=step;
  const keys=targets.map(target=>target.group+'/'+target.name);
  updateSelection(keys,keys.at(-1));
  notice(`${keys.length}件の要素を貼り付けました。`);return true;
 }
 async function planRootOrder(entries,from,to){
  const drawn=drawnEntries(entries),indexByKey=new Map(drawn.map((entry,index)=>[entry.key,index]));
  const owners=drawn.map(entry=>entry.eventChild?indexByKey.get(entry.ownerKey):null);
  const plan=await api('/api/scene/reorder-roots',{from,to,owners},{quiet:true});
  return plan.map(index=>drawn[index]);
 }
 async function reorderLayer(sourceKey,targetKey,{full=false}={}){
  if(!sourceKey||!targetKey||sourceKey===targetKey||(!full&&searchText.trim()))return false;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const entries=normalized();
  const from=entries.findIndex(e=>e.key===sourceKey),to=entries.findIndex(e=>e.key===targetKey);
  if(from<0||to<0)return false;
  const order=await planRootOrder(entries,from,to);
  if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)return false;
  mutate(d=>{
   d.asset_order=order.filter(entry=>!entry.eventChild).map(entry=>entry.ref);
   order.forEach((entry,index)=>{if(entry.eventChild)entry.eventAsset.layer=index;});
  },{full});
  focusSelection(sourceKey);return true;
 }
 // Preserve DOM nodes, focus and scroll while a held key repeats.
 function refreshTransformFields(){
  const entry=readEntries().find(e=>e.key===selected);if(!entry)return;
  for(const key of ['px','py','sx','sy','degrees','rotate']){
   const input=el('field-'+key);if(input)input.value=String(key==='degrees'?value(entry,'rotate')*180/Math.PI:value(entry,key,key==='sx'||key==='sy'?1:0));
  }
  if(entry.group==='window'&&el('window-display-size'))el('window-display-size').textContent=`表示サイズ：${windowDimensions(entry.item).join(' × ')} px（四隅と枠の厚さは原寸）`;
  for(const key of ['x','y','z']){const input=el('iso-'+key);if(input&&entry.item.isometric)input.value=String(entry.item.isometric[key]);}
 }
 function nudge(event,entries,dx,dy,field=null){
  event.preventDefault();
  if(!entries.length||drag||marquee||panDrag){endNudge();return true;}
  const doc=state.doc,selection=JSON.stringify(entries.map(e=>e.key)),target=event.target;
  const previous=nudgeSession;
  const continuing=previous?.doc===doc&&previous.data===doc.data&&previous.original===doc.original&&previous.key===event.key&&previous.target===target&&previous.selection===selection&&state.history.at(-1)===previous.snapshot&&!state.future.length;
  // A repeat must never begin a new gesture after a focus/selection change.
  if(event.repeat&&!continuing){endNudge();return true;}
  const step=event.shiftKey?NUDGE_LARGE_STEP:NUDGE_STEP;
  // Snapped isometric objects move along their world-axis lattice. A shared
  // displacement preserves the relative positions of a multi-selection.
  const grid=entries.find(e=>e.item.isometric?.snap)?.item.isometric;
  const moveX=dx*step*(grid?.tile_width??1),moveY=dy*step*(grid?.tile_height??1);
  const updates=[];
  for(const entry of entries){
   const next={px:value(entry,'px'),py:value(entry,'py')};
   if(entry.item.isometric)next.isometric={...entry.item.isometric};
   if(field){
    const typed=Number(event.target.value);
    if(!event.target.value.trim()||!Number.isFinite(typed)||Math.abs(typed)>POSITION_LIMIT){endNudge();return true;}
    if(!syncIsoFromWorld(next,field==='px'?typed:next.px,field==='py'?typed:next.py)){endNudge();return true;}
   }
   const desiredX=next.px+moveX,desiredY=next.py+moveY;
   if(!syncIsoFromWorld(next,desiredX,desiredY)||
      !Number.isFinite(next.px)||!Number.isFinite(next.py)||Math.abs(next.px)>POSITION_LIMIT||Math.abs(next.py)>POSITION_LIMIT||
      Math.abs(next.px-desiredX)>1e-6||Math.abs(next.py-desiredY)>1e-6){
    endNudge();if(!event.repeat)notice('座標範囲または等角座標の吸着間隔により、この方向へ一括移動できません。',true);return true;
   }
   if(next.px!==value(entry,'px')||next.py!==value(entry,'py'))updates.push([entry,next]);
  }
  if(!updates.length)return true;
  const coalesce=event.repeat&&continuing?previous.snapshot:null;
  const snapshot=changeDoc(d=>{for(const [entry,next] of updates)Object.assign(groupData(d,entry.group)[entry.name],next);},{coalesceWith:coalesce});
  if(snapshot)nudgeSession={doc,data:doc.data,original:doc.original,key:event.key,target,selection,snapshot};
  snapGuides=[];refreshTransformFields();updateToolbar();drawSoon();return true;
 }
 function keyboard(event){
  if(state.route!=='scene'||!state.doc||!el('edit')||event.target.closest('.sidebar,.file-panel')){endNudge();return false;}
  const shortcut=event.ctrlKey||event.metaKey;
  const inText=!!event.target.closest('input:not([type=checkbox]),textarea,select,[contenteditable]');
  if(document.querySelector('#modal-host .dialog')||sceneContextMenu){endNudge();return false;}
  if(scrollDrag&&event.key==='Escape'){event.preventDefault();cancelScrollDrag();return true;}
  const direction=Object.hasOwn(ARROW_DIRECTIONS,event.key)?ARROW_DIRECTIONS[event.key]:null;
  if(direction&&!shortcut&&!event.altKey){
   const field=event.target===el('field-px')?'px':event.target===el('field-py')?'py':null;
   if(field&&direction[1]){
    const entry=readEntries().find(e=>e.key===selected);
    return nudge(event,entry?[entry]:[],field==='px'?direction[1]:0,field==='py'?direction[1]:0,field);
   }
   if(event.target===el('edit')||event.target.closest('#scene-layers [data-pick]')){
    const entries=normalized();
    const shown=editorPreviewSync&&!previewDocument?previewSnapshot(entries).visibleKeys:null;
    return nudge(event,entries.filter(e=>selectedKeys.has(e.key)&&!visible.has(e.key)&&(!shown||shown.has(e.key))),...direction);
   }
   endNudge();return false;
  }
  if(event.key==='Shift')return false;
  endNudge();
  if(inText||selectedText())return false;
  const key=event.key.toLowerCase();
  const inWorkspace=event.target===el('edit')||!!event.target.closest('#scene-layers [data-pick],#scene-layers [data-select-layer]');
  if(!inWorkspace)return false;
  if(event.key==='F2'&&!shortcut&&!event.altKey&&selectedKeys.size===1){event.preventDefault();renameAsset();return true;}
  if(shortcut&&key==='a'){event.preventDefault();if(event.target===el('edit'))updateSelection(normalized().filter(e=>!visible.has(e.key)).map(e=>e.key));else selectListed();return true;}
  if(shortcut&&key==='c'){event.preventDefault();copyAsset();return true;}
  if(shortcut&&key==='v'){event.preventDefault();void attempt(pasteAsset);return true;}
  if(event.key==='Delete' || event.key==='Backspace'){
   event.preventDefault();deleteAsset();return true;
  }
  return false;
 }
 window.addEventListener('keyup',event=>{if(nudgeSession?.key===event.key)endNudge();});
 window.addEventListener('blur',()=>{endNudge();cancelScrollDrag();});
 document.addEventListener('focusin',endNudge);
 document.addEventListener('pointerdown',endNudge);
 // Selected materials are previewed without loading raw local filesystem URLs.
 function attachSceneImagePreview(host,select,preview,status){
  let serial=0;
  const display=async()=>{
   const request=++serial,file=select.value;
   preview.removeAttribute('src');status.textContent=file?'画像を取得中…':'素材を選択してください。';
   if(!file)return;
   try{
    const result=await api('/api/scene/image',{group:'image',entry:{file:'./'+file}});
    if(request!==serial||!host.isConnected)return;
    preview.src=result.image;status.textContent=`${result.width} × ${result.height} px`;
   }catch(error){if(request===serial&&host.isConnected)status.textContent=error.message;}
  };
  select.addEventListener('change',()=>attempt(display));attempt(display);
 }
 function sceneImagePreviewMarkup(prefix){return `<div class="scene-asset-preview"><img id="${prefix}-thumb" alt="選択素材のプレビュー"><small id="${prefix}-status" role="status">素材を選択してください。</small></div>`;}
 function staticSourceMarkup(selectId,prefix){
  return folderSelectorMarkup(selectId,true)+`<div class="field" id="${prefix}-sprite-fields" hidden><label for="${prefix}-sprite-search">Spriteを検索</label><input type="search" id="${prefix}-sprite-search" placeholder="スプライトキーで検索"><label for="${prefix}-sprite">plistのスプライト</label><select id="${prefix}-sprite"></select><small id="${prefix}-sprite-count"></small></div>`+sceneImagePreviewMarkup(prefix);
 }
 function attachStaticSourcePicker(host,selectId,prefix){
  const file=host.querySelector('#'+selectId),sprite=host.querySelector('#'+prefix+'-sprite'),search=host.querySelector('#'+prefix+'-sprite-search'),fields=host.querySelector('#'+prefix+'-sprite-fields'),count=host.querySelector('#'+prefix+'-sprite-count'),image=host.querySelector('#'+prefix+'-thumb'),status=host.querySelector('#'+prefix+'-status');
  let generation=0,frames=[],atlas=null,ready=null;
  const active=()=>file.isConnected;
  function paintSprites(){
   const old=sprite.value,query=search.value.trim().toLowerCase(),names=frames.filter(name=>name.toLowerCase().includes(query));
   sprite.replaceChildren(...names.map(name=>new Option(name,name)));
   sprite.value=names.includes(old)?old:(names[0]||'');count.textContent=`${names.length} / ${frames.length}件`;
  }
  function candidate(){
   if(!file.value)return null;
   if(!isPlist(file.value))return {file:'./'+file.value};
   if(!atlas||atlas.path!==file.value||!frames.includes(sprite.value))return null;
   return {source:{type:'plist_sprite',plist:'./'+file.value,sprite:sprite.value,texture:atlas.mode}};
  }
  async function preview(){
   const ticket=++generation,entry=candidate();ready=null;image.removeAttribute('src');
   status.textContent=entry?'プレビューを読み込み中…':'素材とスプライトを選択してください。';
   if(!entry)return;
   try{const result=await api('/api/scene/image',{group:'image',entry}, {quiet:true});
    if(ticket!==generation||!active())return;
    image.src=result.image;status.textContent=`${result.width} × ${result.height} px`;ready=entry;
   }catch(error){if(ticket===generation&&active())status.textContent=error.message;}
  }
  async function load(){
   const ticket=++generation,path=file.value;ready=null;atlas=null;frames=[];sprite.replaceChildren();search.value='';image.removeAttribute('src');
   fields.hidden=!isPlist(path);search.disabled=true;sprite.disabled=true;
   if(fields.hidden){await preview();return;}
   status.textContent='plistを読み込み中…';count.textContent='';
   try{const result=await api('/api/atlas/open',{path}, {quiet:true});
    if(ticket!==generation||!active()||file.value!==path)return;
    atlas={path,mode:result.texture_mode};frames=(result.frames||[]).map(f=>f.name);search.disabled=false;sprite.disabled=false;paintSprites();await preview();
   }catch(error){if(ticket===generation&&active())status.textContent=error.message;}
  }
  file.addEventListener('change',()=>attempt(load));sprite.onchange=()=>attempt(preview);search.oninput=()=>{if(atlas){paintSprites();attempt(preview);}};
  return async ()=>{const current=candidate();if(!current)throw Error('素材とスプライトを選択してください。');if(current.source&&JSON.stringify(current)!==JSON.stringify(ready))await api('/api/scene/image',{group:'image',entry:current});if(JSON.stringify(current)!==JSON.stringify(candidate()))throw Error('素材の選択が変更されました。再度実行してください。');return clone(current);};
 }
 function stateSource(entry){return entry.source?clone(entry):{...entry,uv:{u0:0,v0:0,u1:1,v1:1}};}
 function folderSelectorMarkup(selectId,includePlist=false){
  return `<div class="scene-folder-browser" data-browser="${esc(selectId)}">
   <div class="scene-folder-controls"><button type="button" class="btn mini ghost" data-dir-up>上へ</button>
    <strong data-dir-current>assets</strong></div>
   <div data-dir-folders class="scene-folder-list" role="navigation" aria-label="素材フォルダー"></div>
   ${includePlist?'<label class="scene-folder-filter">素材形式<select data-dir-kind><option value="all">すべて（画像・plist）</option><option value="image">画像（UV指定）</option><option value="atlas">plist（スプライトキー）</option></select></label>':''}
   <label class="scene-folder-filter">フォルダー内のファイル名検索<input type="search" data-dir-filter placeholder="ファイル名を検索"></label>
   <select id="${esc(selectId)}" size="7" aria-label="素材ファイル" required></select><small data-dir-count></small>
  </div>`;
 }
 function attachFolderSelector(host,selectId,kind='image',options={}){
  const wrap=host.querySelector(`[data-browser="${selectId}"]`),select=host.querySelector('#'+selectId),
        folders=wrap.querySelector('[data-dir-folders]'),current=wrap.querySelector('[data-dir-current]'),
        up=wrap.querySelector('[data-dir-up]'),filter=wrap.querySelector('[data-dir-filter]'),count=wrap.querySelector('[data-dir-count]'),format=wrap.querySelector('[data-dir-kind]');
  // Avoid deriving directories from a truncated (1,500-file) global search.
  // Every directory, including empty or non-image-only folders, is discoverable.
  let directory=options.initialDirectory||state.sceneAssetDirectory||'assets',listed=null,generation=0;
  const persist=()=>{if(options.persist===false)return;state.sceneAssetDirectory=directory;
   api('/api/ui/preferences',{scene_asset_directory:directory}).catch(error=>notice(error.message,true));};
  function paint(){
   if(!listed)return;
   const query=filter.value.trim().toLocaleLowerCase();
   current.textContent=directory;current.title=directory;up.disabled=directory==='assets';
   folders.replaceChildren(...listed.directories.map(entry=>{
    const button=document.createElement('button');button.type='button';button.className='btn mini secondary';
    button.textContent=entry.name+'/';button.dataset.openDir=entry.path;
    button.title=entry.path;button.onclick=()=>attempt(()=>navigate(entry.path));return button;
   }));
   // Directories are never hidden by a file search, including in assets/image/.
   const entries=listed.files.filter(entry=>(!query||entry.name.toLocaleLowerCase().includes(query))&&(!format||format.value==='all'||(format.value==='atlas'&&isPlist(entry.path))||(format.value==='image'&&!isPlist(entry.path))));
   const old=select.value;
   select.replaceChildren(...entries.map(entry=>new Option(entry.name,entry.path)));
   select.value=entries.some(entry=>entry.path===old)?old:(entries[0]?.path||'');
   count.textContent=`${listed.directories.length}フォルダー / ${entries.length}素材`;
   if(old!==select.value)select.dispatchEvent(new Event('change',{bubbles:true}));
  }
  async function navigate(next,persistChoice=true){
   const request=++generation;
   count.textContent='フォルダーを読み込み中…';folders.replaceChildren();select.replaceChildren();select.dispatchEvent(new Event('change',{bubbles:true}));
   const url='/api/scene/folder?kind='+encodeURIComponent(kind)+'&directory='+encodeURIComponent(next);
   try{
    const result=await api(url);
    if(request!==generation||!select.isConnected)return;
    directory=result.directory;listed=result;filter.value='';paint();
    if(persistChoice)persist();
   }catch(error){
    if(request!==generation||!select.isConnected)return;
    if(!persistChoice&&next!=='assets'){await navigate('assets',false);return;}
    count.textContent=error.message;notice(error.message,true);
   }
  }
  up.onclick=()=>{if(directory!=='assets')attempt(()=>navigate(directory.split('/').slice(0,-1).join('/')||'assets'));};
  filter.oninput=paint;if(format)format.onchange=paint;
  attempt(()=>navigate(directory,false));
  return select;
 }

 async function openSceneAssetBrowser(){
  const [images,animations,atlases]=await Promise.all(['image','motion','atlas'].map(async kind=>(await api('/api/files?kind='+kind)).files));
  const lists={image:images.filter(f=>/\.(png|jpe?g|webp)$/i.test(f.path)),animation:animations.filter(f=>/\.(exportjson|json)$/i.test(f.path)),atlas:atlases};
  modal('素材プレビュー',`<div class="field-row"><div class="field"><label>形式</label><select id="scene-library-kind"><option value="image">画像</option><option value="animation">アニメーション</option><option value="atlas">plistアトラス</option></select></div><div class="field"><label>ファイル名・パスで検索</label><input id="scene-library-filter" placeholder="素材を検索"></div></div>
   <div class="scene-library"><div><select id="scene-library-files" size="12" aria-label="素材一覧"></select><small id="scene-library-count"></small></div>
   <div class="scene-library-picture"><div class="scene-asset-preview"><img id="scene-library-image" alt="素材のプレビュー"><small id="scene-library-status" role="status"></small></div>
   <div class="field" id="scene-library-motion-wrap" hidden><label>Motion</label><select id="scene-library-motion"></select></div>
   <div class="field" id="scene-library-sprite-wrap" hidden><label>Sprite</label><select id="scene-library-sprite"></select></div></div></div>`,null,'閉じる');
  const host=$('#modal-host'),kind=host.querySelector('#scene-library-kind'),filter=host.querySelector('#scene-library-filter'),list=host.querySelector('#scene-library-files'),count=host.querySelector('#scene-library-count'),image=host.querySelector('#scene-library-image'),status=host.querySelector('#scene-library-status'),motion=host.querySelector('#scene-library-motion'),sprite=host.querySelector('#scene-library-sprite');
  host.querySelector('.dialog').classList.add('scene-library-dialog');
  let sequence=0;
  const showFiles=()=>{
   const query=filter.value.trim().toLowerCase(),matches=lists[kind.value].filter(f=>f.path.toLowerCase().includes(query));
   list.replaceChildren(...matches.slice(0,160).map(f=>new Option(f.path,f.path)));
   if(list.options.length)list.selectedIndex=0;
   count.textContent=`${matches.length}件該当（最大160件表示）`;
   updatePreview();
  };
  const updatePreview=async()=>{
   const generation=++sequence,path=list.value,type=kind.value;
   image.removeAttribute('src');status.textContent=path?'読み込み中…':'対象素材がありません。';
   motion.parentElement.hidden=type!=='animation';sprite.parentElement.hidden=type!=='atlas';
   if(!path)return;
   try{
    let entry={file:'./'+path},group='image';
    if(type==='animation'){
     const data=await api('/api/scene/animation-info',{entry});
     if(generation!==sequence||!host.isConnected)return;
     motion.replaceChildren(...data.movements.map(m=>new Option(`${m.name} (${m.duration}f)`,m.name)));
     if(!motion.value){status.textContent='この素材にMotionはありません。';return;}
     entry.key=motion.value;group='animation';
    }else if(type==='atlas'){
     const data=await api('/api/atlas/open',{path});
     if(generation!==sequence||!host.isConnected)return;
     sprite.replaceChildren(...data.frames.map(f=>new Option(f.name,f.name)));
     if(!sprite.value){status.textContent='このplistにSpriteはありません。';return;}
     entry={source:{type:'plist_sprite',plist:'./'+path,sprite:sprite.value}};
    }
    const result=await api('/api/scene/image',{group,entry,frame:0});
    if(generation!==sequence||!host.isConnected)return;
    image.src=result.image;status.textContent=`${result.width} × ${result.height} px`;
   }catch(error){if(generation===sequence&&host.isConnected)status.textContent=error.message;}
  };
  const refreshVariant=async()=>{
   const generation=++sequence,path=list.value,type=kind.value;
   if(!path)return;
   try{
    const entry=type==='animation'?{file:'./'+path,key:motion.value}:{source:{type:'plist_sprite',plist:'./'+path,sprite:sprite.value}};
    const result=await api('/api/scene/image',{group:type==='animation'?'animation':'image',entry,frame:0});
    if(generation!==sequence||!host.isConnected)return;
    image.src=result.image;status.textContent=`${result.width} × ${result.height} px`;
   }catch(error){if(generation===sequence&&host.isConnected)status.textContent=error.message;}
  };
  kind.onchange=showFiles;filter.oninput=showFiles;list.onchange=()=>attempt(updatePreview);
  motion.onchange=()=>attempt(refreshVariant);sprite.onchange=()=>attempt(refreshVariant);
  showFiles();
 }
 function uniqueAssetName(group){
  const existing=groupData(state.doc.data,group);
  const base='new_'+group.replace(/[^\p{L}\p{N}]+/gu,'_').replace(/^_+|_+$/g,'');
  if(!Object.hasOwn(existing,base))return base;
  for(let i=2;i<10000;i++)if(!Object.hasOwn(existing,base+'_'+i))return base+'_'+i;
  throw Error('追加できる要素名がありません。');
 }
 function createAsset(groupOverride=null,spawn=null,sourceMode='default'){
  const group=typeof groupOverride==='string'&&groups.includes(groupOverride)?groupOverride:el('new-group').value;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  attempt(async()=>{
   const supportsPlist=PLIST_GROUPS.has(group);
   // Directory navigation is authoritative, even when only plist files exist.
   let readSource=null;
   const nameDefault=uniqueAssetName(group);
   const coord=spawn?{px:Math.max(-W/2,Math.min(W/2,Math.round(spawn.wx/(snap?snapStep:1))*(snap?snapStep:1))),
                       py:Math.max(-H/2,Math.min(H/2,Math.round(spawn.wy/(snap?snapStep:1))*(snap?snapStep:1)))}:{px:0,py:0};
   const positionInfo=(spawn?`<p class="scene-add-position">配置位置：X ${coord.px} / Y ${coord.py}</p>`:'')+(sourceMode==='uv'&&supportsPlist?'<p class="muted">通常画像は配置後にUVを指定します。plistはスプライトキーを選択して直接配置します。</p>':'');
   modal('要素を追加',positionInfo+field('new-name','名前',nameDefault)+`<div class="field"><label>${supportsPlist?'素材（画像・plist）':'素材（ディレクトリ別）'}</label>${supportsPlist?staticSourceMarkup('new-file','new-asset'):folderSelectorMarkup('new-file')}</div>`+(group==='animation'?`<div class="field"><label>Motion（素材から取得）</label><select id="new-motion"><option value="">読み込み中...</option></select><small id="new-motion-status" class="muted"></small></div>${sceneImagePreviewMarkup('new-animation')}`:supportsPlist?'':sceneImagePreviewMarkup('new-asset')),async host=>{
    const nameInput=$('#new-name',host),fileInput=$('#new-file',host);
    const name=nameInput.value.trim(),file=fileInput.value;
    const current=()=>state.doc===doc&&JSON.stringify(doc.data)===baseline&&nameInput.isConnected&&
     nameInput.value.trim()===name&&fileInput.value===file;
    if(!current())return false;
    if(!file){notice('配置する素材ファイルを選択してください。',true);return false;}
    const registry=group==='animation'?doc.data.assets.animation:doc.data.assets.ui?.[group];
    if(!/^[\p{L}\p{N}_.-]{1,128}$/u.test(name)||Object.hasOwn(registry??{},name)){
     notice('名前の形式または重複を確認してください。',true);return false;
    }
    let entry={px:coord.px,py:coord.py,sx:1,sy:1,rotate:0};const reference='./'+file;
    const source=supportsPlist?await readSource():null;
    if(group==='button'||group==='toggle button'){
     entry.state=group==='button'?{'idle':stateSource(source),'on push':stateSource(source)}:{'off':stateSource(source),'on':stateSource(source)};
     if(group==='toggle button')entry.default='off';
    }else if(group==='animation'){entry.file=reference;entry.key=$('#new-motion',host).value.trim();if(!entry.key){notice('素材に含まれるMotionを選択してください。',true);return false;}}
    else if(group==='window'){
     const image=await api('/api/scene/image',{group:'image',entry:{file:reference}});
     if(image.width<3||image.height<3)throw Error('9スライスには幅・高さが各3px以上の画像が必要です。');
     if($('#new-file',host).value!==file)throw Error('素材が変更されました。再度実行してください。');
     const l=Math.max(1,Math.floor(image.width/5)),t=Math.max(1,Math.floor(image.height/5));
     const core=clock();
     entry={...entry,file:reference,size:{width:Math.min(WINDOW_MAX_SIDE,core.window_scaled_dimension(image.width,1.5)),height:Math.min(WINDOW_MAX_SIDE,core.window_scaled_dimension(image.height,1.5))},slice:{left:l,right:l,top:t,bottom:t},fill:'repeat',alpha:'source'};
     const error=windowGeometryError(entry,image);if(error)throw Error(error);
    }
    else Object.assign(entry,source||{file:reference});
    if(group==='image'&&sourceMode==='isometric')entry.isometric=createIsoAtWorld(coord.px,coord.py);
    if(!current())return false;
    const plan=await api('/api/scene/insert-root',{
     document:{...sceneEditProjection(doc.data),scene:'draft'},
     reference:(group==='animation'?'animation.':'ui.'+group+'.')+name,record:entry
    },{quiet:true});
    if(!current())return false;
    mutate(d=>{
     Object.defineProperty(groupData(d,group),name,{value:plan.record,enumerable:true,configurable:true,writable:true});
     d.asset_order=plan.asset_order;
    });
    focusSelection(group+'/'+name);
    if(sourceMode==='uv'&&group!=='animation'&&!source?.source)setTimeout(()=>attempt(openSourceEditor),0);
    return true;
   },'追加');
   if(supportsPlist)readSource=attachStaticSourcePicker($('#modal-host'),'new-file','new-asset');
   attachFolderSelector($('#modal-host'),'new-file',group==='animation'?'motion':supportsPlist?'scene_image':'image');
   if(group!=='animation'&&!supportsPlist){const host=$('#modal-host');attachSceneImagePreview(host,host.querySelector('#new-file'),host.querySelector('#new-asset-thumb'),host.querySelector('#new-asset-status'));}
   if(group==='animation'){
    const host=$('#modal-host'),fileNode=host.querySelector('#new-file'),motionNode=host.querySelector('#new-motion');
    let fetchSeq=0,previewSeq=0;
    const showAnimationPreview=async()=>{
     const image=host.querySelector('#new-animation-thumb'),status=host.querySelector('#new-animation-status');
     const generation=++previewSeq;
     image.removeAttribute('src');status.textContent='読み込み中…';
     if(!motionNode.value){status.textContent='Motionを選択してください。';return;}
     try{
      const result=await api('/api/scene/image',{group:'animation',entry:{file:'./'+fileNode.value,key:motionNode.value},frame:0});
      if(generation!==previewSeq||!host.isConnected)return;
      image.src=result.image;status.textContent=`${result.width} × ${result.height} px`;
     }catch(error){if(generation===previewSeq&&host.isConnected)status.textContent=error.message;}
    };
    motionNode.onchange=()=>attempt(showAnimationPreview);
    const load=async()=>{
     const request=++fetchSeq;motionNode.disabled=true;motionNode.innerHTML='<option value="">読み込み中...</option>';
     host.querySelector('#new-motion-status').textContent='';
     if(!fileNode.value){motionNode.innerHTML='<option value="">素材を選択してください</option>';return;}
     try{
      const result=await api('/api/scene/animation-info',{entry:{file:'./'+fileNode.value}});
      if(request!==fetchSeq||!host.isConnected)return;
      const motions=(result.movements||[]).filter(m=>typeof m.name==='string'&&m.name);
      motionNode.innerHTML=motions.map(m=>`<option value="${esc(m.name)}">${esc(m.name)}（${m.duration}f）</option>`).join('')||'<option value="">Motionがありません</option>';
      motionNode.disabled=!motions.length;
      host.querySelector('#new-motion-status').textContent=motions.length+'件のMotion';
      attempt(showAnimationPreview);
     }catch(error){if(request===fetchSeq&&host.isConnected){motionNode.innerHTML='<option value="">読み込みに失敗しました</option>';
      host.querySelector('#new-motion-status').textContent=error.message;}}
    };
    fileNode.addEventListener('change',()=>attempt(load));attempt(load);
   }
  });
 }
 // Update only group/default, never the assets or their references.
 // Validate the entire operation before changing any record.
 async function configureToggleGroup(doc,names,group,initial){
  const items=doc.assets.ui['toggle button']||{};
  const members=new Set(names);
  if(!members.size||[...members].some(name=>!Object.hasOwn(items,name)))throw Error('対象のトグルを選択してください。');
  if(group&&(!validateAssetName(group)||members.size<TOGGLE_GROUP_MIN_MEMBERS||!members.has(initial)))throw Error('グループ名・2個以上のトグル・初期ONを指定してください。');
  const toggles=Object.entries(items).map(([name,item])=>[name,{group:item.group,default:item.default}]);
  const changes=await api('/api/scene/configure-toggle-group',{toggles,members:[...members],group,initial},{quiet:true});
  return changes.map(([index,field,value])=>[toggles[index][0],field,value]);
 }
 function applyToggleGrouping(doc,changes){
  const items=doc.assets.ui['toggle button'];
  for(const [name,field,value] of changes){
   if(value===null)delete items[name][field];
   else items[name][field]=value;
  }
 }
 async function planToggleInitial(doc,name,next){
  const toggles=Object.entries(doc.assets.ui['toggle button']||{}).map(([name,item])=>[name,{group:item.group,default:item.default}]);
  const changes=await api('/api/scene/set-toggle-initial',{toggles,name,default:next},{quiet:true});
  return changes.map(([index,field,value])=>[toggles[index][0],field,value]);
 }
 function editToggleGrouping(entries=selectedEntries()){
  const selectedToggles=entries.filter(e=>e.group==='toggle button');
  if(!selectedToggles.length||selectedToggles.length!==entries.length)return;
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const toggles=readEntries(doc.data).filter(e=>e.group==='toggle button');
  const chosen=new Set(selectedToggles.map(e=>e.name)),byName=new Map(toggles.map(e=>[e.name,e]));
  const groupNames=[...new Set(toggles.map(e=>e.item.group).filter(Boolean))];
  const sharedGroups=new Set(selectedToggles.map(e=>e.item.group||''));
  const current=sharedGroups.size===1?selectedToggles[0].item.group||'':'';
  let nextId=1;while(groupNames.includes('switch_'+nextId))nextId++;
  modal('排他トグル設定',`
   <div class="field"><label for="scene-toggle-mode">動作方式</label><select id="scene-toggle-mode"><option value="exclusive">排他トグル（常に1個だけON）</option><option value="independent">独立トグル（個別にON/OFF）</option></select></div>
   <div id="scene-toggle-group-fields">
    <div class="field"><label for="scene-toggle-destination">排他グループ</label><select id="scene-toggle-destination"><option value="">新規グループを作成</option>${groupNames.map(name=>`<option value="${esc(name)}" ${name===current?'selected':''}>${esc(name)}</option>`).join('')}</select></div>
    <div id="scene-toggle-group-name-field">${field('scene-toggle-group','新しいグループ名','switch_'+nextId)}</div>
   </div>
   <div class="field"><label id="scene-toggle-member-label">グループに含めるトグル（2個以上）</label>
    <div class="scene-toggle-members" role="group" aria-labelledby="scene-toggle-member-label">${toggles.map(e=>`<label class="scene-toggle-member"><input type="checkbox" data-toggle-member value="${esc(e.name)}"><span>${esc(e.name)}<small>${e.item.group?'排他：'+esc(e.item.group):'独立'} ／ 初期${e.item.default==='on'?'ON':'OFF'}</small></span></label>`).join('')}</div>
   </div>
   <div class="field" id="scene-toggle-initial-field"><label for="scene-toggle-initial">初期ONにするトグル</label><select id="scene-toggle-initial"></select></div>
   <p class="muted" id="scene-toggle-group-summary" aria-live="polite"></p>
   <p class="muted" id="scene-toggle-group-help"></p>`,async host=>{
    if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中にシーンが変更されました。設定画面を開き直してください。');
    const exclusive=host.querySelector('#scene-toggle-mode').value==='exclusive';
    const destination=host.querySelector('#scene-toggle-destination').value;
    const group=exclusive?(destination||host.querySelector('#scene-toggle-group').value.trim()):'';
    const names=[...host.querySelectorAll('[data-toggle-member]:checked')].map(input=>input.value);
    if(exclusive){
     if(!validateAssetName(group))throw Error('グループ名は1～128文字の英数字・_・-・.を指定してください。');
     if(!destination&&groupNames.includes(group))throw Error('同名のグループが存在します。既存グループを選択してください。');
     if(names.length<TOGGLE_GROUP_MIN_MEMBERS)throw Error('排他トグルは2個以上選択してください。');
    }
    if(!names.length)throw Error('対象のトグルを選択してください。');
    const initial=exclusive?host.querySelector('#scene-toggle-initial').value:'';
    const mode=host.querySelector('#scene-toggle-mode');
    const changes=await configureToggleGroup(doc.data,names,group,initial);
    if(!mode.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中にシーンが変更されました。設定画面を開き直してください。');
    mutate(d=>applyToggleGrouping(d,changes),{full:false});
    return true;
   },'適用');
  const host=$('#modal-host'),mode=host.querySelector('#scene-toggle-mode'),destination=host.querySelector('#scene-toggle-destination'),
   inputs=[...host.querySelectorAll('[data-toggle-member]')],initial=host.querySelector('#scene-toggle-initial');
  const refresh=()=>{
   const exclusive=mode.value==='exclusive',group=destination.value;
   host.querySelector('#scene-toggle-group-fields').hidden=!exclusive;
   host.querySelector('#scene-toggle-group-name-field').hidden=!!group;
   host.querySelector('#scene-toggle-initial-field').hidden=!exclusive;
   host.querySelector('#scene-toggle-member-label').textContent=exclusive?'グループに含めるトグル（2個以上）':'独立トグルに戻す対象';
   const members=inputs.filter(input=>input.checked).map(input=>byName.get(input.value));
   const previous=initial.value;
   const active=members.find(e=>e.name===previous)||members.find(e=>e.item.group===group&&e.item.default==='on')||members.find(e=>e.item.default==='on')||members[0];
   initial.innerHTML=members.map(e=>`<option value="${esc(e.name)}" ${e===active?'selected':''}>${esc(e.name)}</option>`).join('');
   host.querySelector('#scene-toggle-group-summary').textContent=`${members.length}個選択中`;
   host.querySelector('#scene-toggle-group-help').textContent=exclusive?
    '選択したトグルを同じグループに設定します。既存グループのチェックを外した要素は独立トグルに戻ります。他のグループから移動した場合、移動元の初期ONを補正し、残り1個の場合は独立トグルに戻します。':
    'チェックした要素の排他設定を解除します。元のグループが1個だけになった場合は残った要素も独立に戻します。';
  };
  const resetMembers=()=>{
   initial.innerHTML='';
   for(const input of inputs){const entry=byName.get(input.value);input.checked=chosen.has(entry.name)||(mode.value==='exclusive'&&!!destination.value&&entry.item.group===destination.value);}
   refresh();
  };
  mode.onchange=resetMembers;destination.onchange=resetMembers;
  for(const input of inputs)input.onchange=refresh;
  resetMembers();
 }
 function createExclusiveToggleGroup(spawn){
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  attempt(async()=>{
   let readSource=null;
   const existing=doc.data.assets.ui?.['toggle button']??{};
   let initial=1;while(Object.values(existing).some(item=>item.group==='switch_'+initial))initial++;
   const groupDefault='switch_'+initial;
   modal('排他トグルを配置',
    `<div class="scene-fields">${field('exclusive-group','グループ名',groupDefault)}${field('exclusive-name','要素名の接頭辞','switch')}
    ${field('exclusive-count','個数',2,'number','min="2" max="12" step="1"')}${field('exclusive-initial','初期ON番号（1始まり）',1,'number','min="1" max="12" step="1"')}</div>
    <div class="field"><label>素材（各状態の画像は配置後に編集可能）</label>${staticSourceMarkup('exclusive-file','exclusive-asset')}</div>`,async host=>{
     const inputs=['exclusive-group','exclusive-name','exclusive-count','exclusive-initial','exclusive-file'].map(id=>$('#'+id,host));
     const values=inputs.map(input=>input.value);
     const current=()=>state.doc===doc&&JSON.stringify(doc.data)===baseline&&
      inputs.every((input,index)=>input.isConnected&&input.value===values[index]);
     if(!current())return false;
     const group=values[0].trim(),prefix=values[1].trim();
     const count=Number(values[2]),on=Number(values[3]);
     if(!/^[\p{L}\p{N}_.-]{1,128}$/u.test(group)||!/^[\p{L}\p{N}_.-]{1,112}$/u.test(prefix)){
      notice('グループ名・要素名の形式を確認してください。',true);return false;
     }
     if(!Number.isSafeInteger(count)||count<2||count>12||!Number.isSafeInteger(on)||on<1||on>count){
      notice('個数は2～12、初期ON番号はその範囲で入力してください。',true);return false;
     }
     const source=await readSource();
     if(!current())return false;
     const plan=await api('/api/scene/insert-exclusive-toggles',{
      document:{...sceneEditProjection(doc.data),scene:'draft'},group,prefix,count,initial:on,
      position:spawn?[spawn.wx,spawn.wy]:[0,0],source:stateSource(source)
     },{quiet:true});
     if(!current())return false;
     mutate(d=>{
      const toggles=groupData(d,'toggle button');
      for(const [name,record] of plan.records)Object.defineProperty(toggles,name,{value:record,enumerable:true,configurable:true,writable:true});
      d.asset_order=plan.asset_order;
     });
     focusSelection('toggle button/'+plan.initial);return true;
    },'配置');
   readSource=attachStaticSourcePicker($('#modal-host'),'exclusive-file','exclusive-asset');
   attachFolderSelector($('#modal-host'),'exclusive-file','scene_image');
  });
 }
 function closeSceneContextMenu(){
  if(sceneContextMenu){sceneContextMenu.remove();sceneContextMenu=null;}
 }
 function editAttachedTexts(e){
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const blank=font=>({text:'',offset_x:0,offset_y:0,font:font||'',font_size:TEXT_DEFAULT_SIZE,color:TEXT_DEFAULT_COLOR});
  const original=attachedTexts(e);
  const draft=original.map(label=>{
   const result=blank();
   if(label&&typeof label==='object')for(const key of Object.keys(result))if(Object.hasOwn(label,key))result[key]=label[key];
   return result;
  });
  if(!draft.length)draft.push(blank());
  let selectedText=0,timer=null;
  modal('テキストを編集：'+e.name,`
   <div class="scene-text-workspace">
    <div class="scene-text-list-pane">
     <div class="scene-text-list-head"><strong>テキスト一覧</strong><button type="button" id="scene-text-add" class="btn mini secondary">追加</button></div>
     <div id="scene-text-list" class="scene-text-list" role="group" aria-label="テキスト一覧"></div>
     <button type="button" id="scene-text-remove" class="btn mini danger">選択したテキストを削除</button>
    </div>
    <div class="scene-text-settings">
     <div id="scene-text-fields">
      <div class="field"><label for="scene-text-content">文字列</label><textarea id="scene-text-content" rows="4" placeholder="表示する文字列を入力"></textarea></div>
      <div class="scene-fields">
       ${field('scene-text-x','Xオフセット（右＋）',0,'number','step="any"')}
       ${field('scene-text-y','Yオフセット（上＋）',0,'number','step="any"')}
       ${field('scene-text-size','フォントサイズ（px）',TEXT_DEFAULT_SIZE,'number','min="1" max="512" step="1"')}
       <div class="field"><label for="scene-text-color">文字色</label><input type="color" id="scene-text-color" value="#ffffff"></div>
       <div class="field"><label for="scene-text-alpha">不透明度（0～255）</label><input type="number" id="scene-text-alpha" min="0" max="255" step="1" value="255"></div>
      </div>
      <div class="field"><label for="scene-text-font">設定済みフォント</label><input id="scene-text-font" readonly placeholder="フォント未選択"></div>
      <details id="scene-text-font-browser"><summary>フォントを選択（TTF・OTF・TTC）</summary>
       ${folderSelectorMarkup('scene-text-font-file')}
       <button type="button" id="scene-text-use-font" class="btn mini secondary">選択したフォントを使用</button>
      </details>
     </div>
     <div id="scene-text-empty" class="muted" hidden>テキストがありません。「追加」で登録できます。</div>
    </div>
    <div class="scene-text-preview-pane">
     <strong>配置プレビュー</strong>
     <canvas id="scene-text-preview" width="480" height="320" aria-label="アセットとテキストの配置プレビュー"></canvas>
     <div id="scene-text-preview-status" class="muted" role="status" aria-live="polite"></div>
     <p class="muted">十字は親アセットの基準点です。文字列の中心をX/Yオフセットで指定します。</p>
    </div>
   </div>`,async()=>{
    if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中にシーンが変更されました。テキスト設定を開き直してください。');
    const candidate=clone(draft),serialized=JSON.stringify(candidate);
    for(const [index,label] of candidate.entries()){
     const error=textLabelError(label);if(error)throw Error(`テキスト ${index+1}：${error}`);
     const raster=await textRasterFor(label).promise;
     if(raster.status!=='ready')throw Error(`テキスト ${index+1}：${raster.reason||'描画を確認できませんでした。'}`);
    }
    if(state.doc!==doc||JSON.stringify(doc.data)!==baseline||JSON.stringify(draft)!==serialized)throw Error('設定が変更されました。内容を確認して再度適用してください。');
    mutate(d=>{const owner=groupData(d,e.group)[e.name];if(candidate.length)owner.texts=candidate;else delete owner.texts;},{full:false});
    return true;
   },'適用');
  const host=$('#modal-host'),dialog=host.querySelector('.dialog'),node=name=>dialog.querySelector('#scene-text-'+name),
   canvas=node('preview'),ctx=canvas.getContext('2d'),list=node('list'),status=node('preview-status');
  dialog.classList.add('scene-text-dialog');
  const labelNow=()=>draft[selectedText];
  const updateRow=()=>{
   const row=list.querySelector('[aria-pressed="true"]');if(row)row.textContent=labelNow()?.text?.trim().replace(/\s+/g,' ').slice(0,70)||'（未入力）';
  };
  function drawList(){
   list.replaceChildren(...draft.map((label,index)=>{
    const button=document.createElement('button');button.type='button';button.className='btn scene-text-row';
    button.dataset.textIndex=String(index);button.setAttribute('aria-pressed',String(index===selectedText));
    button.textContent=typeof label.text==='string'&&label.text.trim()?label.text.trim().replace(/\s+/g,' ').slice(0,70):'（未入力）';
    button.onclick=()=>{selectedText=index;showFields();};return button;
   }));
   node('add').disabled=draft.length>=TEXT_MAX_PER_ASSET;
   node('remove').disabled=!labelNow();
  }
  function showFields(){
   const label=labelNow();node('fields').hidden=!label;node('empty').hidden=!!label;
   if(label){
    node('content').value=typeof label.text==='string'?label.text:'';
    node('x').value=typeof label.offset_x==='number'?label.offset_x:'';
    node('y').value=typeof label.offset_y==='number'?label.offset_y:'';
    node('size').value=typeof label.font_size==='number'?label.font_size:'';
    const color=typeof label.color==='string'&&/^#[0-9a-f]{8}$/i.test(label.color)?label.color:TEXT_DEFAULT_COLOR;
    node('color').value=color.slice(0,7);node('alpha').value=parseInt(color.slice(7),16);
    node('font').value=typeof label.font==='string'?label.font:'';
   }
   drawList();schedule();
  }
  function refresh(){
   if(!canvas.isConnected)return;
   const parent={...e,item:{...e.item,texts:draft}},width=canvas.width,height=canvas.height,
    origin=[W/2+value(parent,'px'),H/2-value(parent,'py')];
   const points=entryCorners(parent).concat(attachedTextCorners(parent),[origin]);
   const xs=points.map(point=>point[0]),ys=points.map(point=>point[1]),
    x0=Math.min(...xs),x1=Math.max(...xs),y0=Math.min(...ys),y1=Math.max(...ys),
    scale=Math.min(2,(width-32)/Math.max(1,x1-x0),(height-32)/Math.max(1,y1-y0));
   ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,width,height);ctx.fillStyle='#182231';ctx.fillRect(0,0,width,height);
   ctx.save();ctx.translate(width/2-(x0+x1)/2*scale,height/2-(y0+y1)/2*scale);ctx.scale(scale,scale);
   drawImageEntry(ctx,parent,false);
   // A small screen-space marker identifies the actual parent origin.
   ctx.strokeStyle='#7dd3fc99';ctx.lineWidth=1/scale;
   ctx.beginPath();ctx.moveTo(origin[0]-6/scale,origin[1]);ctx.lineTo(origin[0]+6/scale,origin[1]);
   ctx.moveTo(origin[0],origin[1]-6/scale);ctx.lineTo(origin[0],origin[1]+6/scale);ctx.stroke();ctx.restore();
   const current=labelNow();
   const error=current?textLabelError(current):'';
   const rasters=draft.map(textRasterFor).filter(Boolean);
   status.textContent=error||rasters.find(r=>r.status==='error')?.reason||
    (rasters.some(r=>r.status==='loading'||r.status==='queued')?'テキストを描画中…':`表示倍率 ${Math.round(scale*100)}%`);
   status.classList.toggle('error',!!error||rasters.some(r=>r.status==='error'));
  }
  function schedule(){
   clearTimeout(timer);
   timer=setTimeout(()=>{if(canvas.isConnected){pruneTextRasters();refresh();}},TEXT_RENDER_DEBOUNCE);
  }
  const number=id=>node(id).value.trim()===''?null:Number(node(id).value);
  function updateColor(){
   const alpha=number('alpha');
   labelNow().color=Number.isInteger(alpha)&&alpha>=0&&alpha<=255?
    (node('color').value+alpha.toString(16).padStart(2,'0')).toUpperCase():'';
  }
  node('content').oninput=()=>{labelNow().text=node('content').value;updateRow();schedule();};
  for(const [id,key] of [['x','offset_x'],['y','offset_y'],['size','font_size']])node(id).oninput=()=>{labelNow()[key]=number(id);schedule();};
  for(const id of ['color','alpha'])node(id).oninput=()=>{updateColor();schedule();};
  node('add').onclick=()=>{
   if(draft.length>=TEXT_MAX_PER_ASSET)return;
   draft.push(blank(labelNow()?.font));selectedText=draft.length-1;showFields();node('content').focus();
  };
  node('remove').onclick=()=>{
   if(!labelNow())return;
   draft.splice(selectedText,1);selectedText=Math.min(selectedText,draft.length-1);showFields();
  };
  const initialFont=typeof labelNow()?.font==='string'?labelNow().font:'';
  const initialDirectory=initialFont.startsWith('./assets/')?initialFont.slice(2).split('/').slice(0,-1).join('/'):'assets';
  const files=attachFolderSelector(dialog,'scene-text-font-file','font',{initialDirectory,persist:false});
  node('font-browser').open=!initialFont;
  node('use-font').onclick=()=>{
   if(!labelNow()||!files.value){notice('フォントファイルを選択してください。',true);return;}
   labelNow().font='./'+files.value;node('font').value=labelNow().font;node('font-browser').open=false;schedule();
  };
  textEditorView={canvas,labels:draft,refresh};showFields();refresh();
 }
 function showSceneContextMenu(event,targetEntry=null){
  if(targetEntry&&selectedText())return;
  event.preventDefault();event.stopPropagation();closeSceneContextMenu();
  const position=targetEntry?null:toCanvas(event),hit=targetEntry||hitTest(event);
  if(hit&&!selectedKeys.has(hit.key))focusSelection(hit.key);
  const menu=document.createElement('div');menu.id='scene-context-menu';menu.className='scene-context-menu';
  menu.setAttribute('role','menu');menu.setAttribute('aria-label','シーンの操作');
  const addHeading=label=>{const node=document.createElement('div');node.className='scene-context-heading';node.textContent=label;menu.append(node);};
  const addItem=(label,callback,disabled=false)=>{
   const node=document.createElement('button');node.type='button';node.className='scene-context-item';
   node.setAttribute('role','menuitem');node.textContent=label;node.disabled=disabled;
   node.addEventListener('click',()=>{closeSceneContextMenu();el('edit')?.focus({preventScroll:true});callback();});menu.append(node);
  };
  if(hit){
   const multiple=selectedKeys.size>1;
   addHeading(multiple?`${selectedKeys.size}件選択中`:'選択：'+hit.name);
   if(hit.group==='toggle button'&&selectedEntries().every(e=>e.group==='toggle button'))addItem('排他トグル設定',()=>attempt(()=>editToggleGrouping()));
   if(multiple){
    addItem('選択要素をコピー',copyAsset);addItem('名前をコピー（文字列）',()=>copySelectionText('name'));addItem('参照名をコピー（文字列）',()=>copySelectionText('ref'));addItem(`${selectedKeys.size}件を削除`,deleteAsset);
   }else{
   addItem('名前を変更（F2）',()=>renameAsset(hit));
   addItem('名前をコピー（文字列）',()=>copySelectionText('name'));addItem('参照名をコピー（文字列）',()=>copySelectionText('ref'));addItem('素材情報をコピー（文字列）',()=>copySources(hit),!sourceDetails(hit).length);
   addItem('テキストを編集',()=>attempt(()=>editAttachedTexts(hit)));
   if(hit.group!=='animation')addItem('素材・UVを編集',()=>attempt(openSourceEditor));
   if(hit.group==='window')addItem('スライス画像の分割線・完成プレビュー',()=>attempt(()=>editWindowSlices(hit)));
   if(hit.group==='button')addItem('シーン遷移を編集',()=>attempt(()=>editButtonTransition(hit)));
   if(['button','toggle button'].includes(hit.group))addItem('動作・イベントを編集',()=>attempt(()=>editElementActions(hit)));
   for(const [destination,label] of conversionOptions(hit))addItem(label,()=>attempt(()=>convertAsset(hit,destination)));
   addItem('コピー',copyAsset);addItem('貼り付け',()=>attempt(pasteAsset),!assetClipboard);
   addItem('複製',duplicateAsset);
   addItem(visible.has(hit.key)?'編集画面で表示':'編集画面で非表示',()=>{
    visible.has(hit.key)?visible.delete(hit.key):visible.add(hit.key);drawLayers();drawSoon();
   });
   addItem('前面へ',()=>orderMove(1));addItem('背面へ',()=>orderMove(-1));
   addItem('左右反転',()=>mutate(d=>{const item=groupData(d,hit.group)[hit.name];item.flip_x=!item.flip_x},{full:false}));
   addItem('上下反転',()=>mutate(d=>{const item=groupData(d,hit.group)[hit.name];item.flip_y=!item.flip_y},{full:false}));
   addItem('削除',deleteAsset);
   }
  }
  if(!hit&&assetClipboard)addItem('コピーした要素をここへ貼り付け',()=>attempt(pasteAsset));
  if(!targetEntry){
  addHeading('ここに要素を追加');
  for(const [label,group,mode] of [
   ['画像を配置','image','default'],['画像をUVで配置','image','uv'],['画像を等角座標で配置','image','isometric'],
   ['ボタンを配置','button','default'],['ボタンをUVで配置','button','uv'],
   ['トグルを配置','toggle button','default'],['トグルをUVで配置','toggle button','uv'],
   ['スライス画像を配置','window','default'],['アニメーションを配置','animation','default']
  ])addItem(label,()=>createAsset(group,position,mode));
  addItem('排他トグルを配置（2個以上）',()=>createExclusiveToggleGroup(position));
  addHeading('シーンの操作');
  addItem('スクロール範囲を設定',()=>attempt(editScrollGroups));
  addItem('背景を設定',()=>attempt(selectBackground));
  addItem('背景全体ボタン',()=>attempt(editBackgroundAction));
  }
  document.body.append(menu);sceneContextMenu=menu;
  const width=menu.offsetWidth,height=menu.offsetHeight;
  menu.style.left=Math.max(4,Math.min(event.clientX,window.innerWidth-width-8))+'px';
  menu.style.top=Math.max(4,Math.min(event.clientY,window.innerHeight-height-8))+'px';
  const first=menu.querySelector('button:not([disabled])');first?.focus({preventScroll:true});
  menu.addEventListener('keydown',e=>{if(e.key==='Escape'){e.preventDefault();closeSceneContextMenu();el('edit')?.focus({preventScroll:true});return}
   if(!['ArrowDown','ArrowUp'].includes(e.key))return;
   e.preventDefault();const enabled=[...menu.querySelectorAll('button:not([disabled])')];const index=enabled.indexOf(document.activeElement);
   enabled[(index+(e.key==='ArrowDown'?1:-1)+enabled.length)%enabled.length]?.focus();
  });
 }
 document.addEventListener('pointerdown',event=>{
  if(sceneContextMenu&&!sceneContextMenu.contains(event.target))closeSceneContextMenu();
 });

 function sourceRecord(e,variant){
  return (e.group==='button'||e.group==='toggle button')?e.item.state?.[variant]:e.item;
 }
 async function editWindowSlices(e,conversion=null){
  const doc=state.doc,original=e.item;
  const baseline=conversion?.baseline??JSON.stringify(doc.data);
  const current=()=>state.doc===doc&&state.route==='scene'&&selected===e.key&&JSON.stringify(doc.data)===baseline;
  const loaded=await api('/api/scene/image',{group:'image',entry:windowSourceRecord(original)});
  if(!current())return;
  const image=new Image();image.src=loaded.image;await image.decode();
  if(!current())return;
  const source={image,width:loaded.width,height:loaded.height};
  let draft=clone(original);
  const border=(extent,base,scale)=>Math.max(1,Math.min(Math.floor(extent/5),Math.floor((Math.min(extent,base,clock().window_scaled_dimension(base,scale))-1)/2)));
  const defaultLeft=border(source.width,Math.min(WINDOW_MAX_SIDE,source.width),draft.sx??1);
  const defaultTop=border(source.height,Math.min(WINDOW_MAX_SIDE,source.height),draft.sy??1);
  if(conversion){
   if(source.width<3&&source.height<3){modal('スライス画像へ変換できません','<p>左右3スライスまたは上下3スライスの中央領域を確保できる画像が必要です。</p>',null,'閉じる');return;}
   const defaults=await api('/api/scene/window-defaults',{entry:original},{quiet:true});
   if(!current())return;
   delete draft.isometric;
   Object.assign(draft,defaults,{fill:'repeat',alpha:'source'});
  }
  if(!draft.size)draft.size={width:Math.min(WINDOW_MAX_SIDE,source.width),height:Math.min(WINDOW_MAX_SIDE,source.height)};
  if(!draft.slice)draft.slice={left:defaultLeft,right:defaultLeft,top:defaultTop,bottom:defaultTop};
  if(!draft.slice_mode)draft.slice_mode='nine';
  const fieldWrap=(id,label,value,min=0)=>`<div class="field" id="${id}-wrap"><label for="${id}">${label} (px)</label><input id="${id}" type="number" value="${esc(value)}" min="${min}" max="8192" step="1"></div>`;
  modal(conversion?'画像からスライス画像へ変換':'スライス画像の分割線・完成プレビュー',(conversion?conversion.description+'<p class="muted">初期の基本サイズは切り出し後の元画像と同じ寸法（各辺8192pxまで）です。分割方式に応じて、必要な辺だけ調整してください。</p>':'')+`<p class="muted">元画像の分割線をドラッグするか、必要な分割幅を入力します。9スライス、左右3スライス、上下3スライスを切り替えながら完成プレビューを確認できます。</p><div class="nine-workspace"><div><h3>元画像・分割線</h3><div class="nine-canvas-wrap"><canvas id="nine-source" aria-label="元画像と分割線"></canvas></div><small>元画像 ${source.width} × ${source.height} px</small></div><div><h3>完成プレビュー</h3><div class="nine-canvas-wrap"><canvas id="nine-result" aria-label="スライス画像の完成プレビュー"></canvas></div><small id="nine-result-size"></small></div></div><div class="scene-fields"><div class="field"><label for="nine-slice-mode">分割方式</label><select id="nine-slice-mode">${labeledOpt(['nine','horizontal','vertical'],windowSliceMode(draft),{nine:'9スライス',horizontal:'左右3スライス',vertical:'上下3スライス'})}</select></div>${fieldWrap('nine-width','基本幅',draft.size.width,1)}${fieldWrap('nine-height','基本高さ',draft.size.height,1)}${fieldWrap('nine-left','左分割',draft.slice.left,0)}${fieldWrap('nine-right','右分割',draft.slice.right,0)}${fieldWrap('nine-top','上分割',draft.slice.top,0)}${fieldWrap('nine-bottom','下分割',draft.slice.bottom,0)}</div><div class="field"><label for="nine-fill">辺・中央の描画</label><select id="nine-fill">${labeledOpt(['repeat','stretch'],draft.fill??'repeat',{repeat:'繰り返し（原寸）',stretch:'伸長'})}</select></div><p id="nine-error" class="uv-dialog-error" role="status"></p>`,async()=>{
   readDraft();const candidate=clone(draft);if(candidate.slice_mode==='nine')delete candidate.slice_mode;const error=windowGeometryError(candidate,source);if(error)throw Error(error);
   await api('/api/scene/image',{group:'window',entry:candidate});
   if(!current()||groupData(doc.data,e.group)[e.name]!==original)throw Error('編集中の要素が変更されました。再度設定してください。');
   if(conversion)return conversion.onApply(candidate);
   mutate(d=>{const target=groupData(d,e.group)[e.name];target.size=clone(candidate.size);target.slice=clone(candidate.slice);target.fill=candidate.fill;target.slice_mode=candidate.slice_mode;if(candidate.slice_mode==='nine')delete target.slice_mode;target.alpha='source';},{full:false});return true;
  },conversion?'変換':'適用');
  const dialog=$('#modal-host .dialog');dialog.classList.add('uv-dialog');
  const node=key=>dialog.querySelector('#nine-'+key),canvas=node('source'),result=node('result');
  const displayScale=Math.min(8,440/source.width,320/source.height);
  canvas.width=Math.max(1,Math.round(source.width*displayScale));canvas.height=Math.max(1,Math.round(source.height*displayScale));
  let scheduled=false,guide=null;
  const edgeKeys=['left','right','top','bottom'];
  function ensureMode(){
   const mode=windowSliceMode(draft);
   if(mode==='horizontal'){draft.slice.top=0;draft.slice.bottom=0;if(draft.slice.left<1)draft.slice.left=defaultLeft;if(draft.slice.right<1)draft.slice.right=defaultLeft;}
   else if(mode==='vertical'){draft.slice.left=0;draft.slice.right=0;if(draft.slice.top<1)draft.slice.top=defaultTop;if(draft.slice.bottom<1)draft.slice.bottom=defaultTop;}
   else{if(draft.slice.left<1)draft.slice.left=defaultLeft;if(draft.slice.right<1)draft.slice.right=defaultLeft;if(draft.slice.top<1)draft.slice.top=defaultTop;if(draft.slice.bottom<1)draft.slice.bottom=defaultTop;}
  }
  function syncModeFields(){
   const mode=windowSliceMode(draft),showHorizontal=mode!=='vertical',showVertical=mode!=='horizontal';
   node('left-wrap').hidden=!showHorizontal;node('right-wrap').hidden=!showHorizontal;node('top-wrap').hidden=!showVertical;node('bottom-wrap').hidden=!showVertical;
  }
  function readDraft(){
   draft.slice_mode=node('slice-mode').value;
   draft.size.width=node('width').value.trim()===''?NaN:Number(node('width').value);
   draft.size.height=node('height').value.trim()===''?NaN:Number(node('height').value);
   edgeKeys.forEach(k=>draft.slice[k]=node(k).value.trim()===''?NaN:Number(node(k).value));
   draft.fill=node('fill').value;ensureMode();
   edgeKeys.forEach(k=>node(k).value=String(draft.slice[k]));
  }
  function activeGuides(){const mode=windowSliceMode(draft);return mode==='horizontal'?['left','right']:mode==='vertical'?['top','bottom']:['left','right','top','bottom'];}
  function draw(){scheduled=false;if(!dialog.isConnected)return;readDraft();syncModeFields();
   const ctx=linearContext(canvas);ctx.clearRect(0,0,canvas.width,canvas.height);ctx.drawImage(image,0,0,canvas.width,canvas.height);
   const {left,right,top,bottom}=draft.slice,mode=windowSliceMode(draft);
   ctx.strokeStyle='#f6c453';ctx.lineWidth=1.5;
   if(mode!=='vertical')for(const x of [left,source.width-right])if(Number.isFinite(x)){ctx.beginPath();ctx.moveTo(x*canvas.width/source.width,0);ctx.lineTo(x*canvas.width/source.width,canvas.height);ctx.stroke();}
   if(mode!=='horizontal')for(const y of [top,source.height-bottom])if(Number.isFinite(y)){ctx.beginPath();ctx.moveTo(0,y*canvas.height/source.height);ctx.lineTo(canvas.width,y*canvas.height/source.height);ctx.stroke();}
   const error=windowGeometryError(draft,source);node('error').textContent=error;
   dialog.querySelector('[data-action=submit]').disabled=!!error;
   if(error){result.width=1;result.height=1;node('result-size').textContent='入力値を確認してください。';return;}
   if(!prepareWindow(draft,source,true)){
    result.width=1;result.height=1;
    node('error').textContent='プレビューの描画サイズが上限を超えています。';
    node('result-size').textContent=`実際の表示サイズ ${windowDimensions(draft).join(' × ')} px（倍率適用後）`;
    return;
   }
   const raster=windowRaster(draft,source),factor=Math.min(1,520/raster.width,320/raster.height);
   result.width=Math.max(1,Math.round(raster.width*factor));result.height=Math.max(1,Math.round(raster.height*factor));
   const target=linearContext(result);target.clearRect(0,0,result.width,result.height);target.drawImage(raster,0,0,result.width,result.height);
   node('result-size').textContent=`実際の表示サイズ ${raster.width} × ${raster.height} px（倍率適用後）`;
  }
  function schedule(){if(!scheduled){scheduled=true;requestAnimationFrame(draw);}}
  ['slice-mode','width','height','left','right','top','bottom','fill'].forEach(k=>node(k).addEventListener(k==='fill'||k==='slice-mode'?'change':'input',schedule));
  function point(event){const box=canvas.getBoundingClientRect();return {x:(event.clientX-box.left)*source.width/box.width,y:(event.clientY-box.top)*source.height/box.height,box};}
  canvas.addEventListener('pointerdown',event=>{if(event.button!==0)return;const {x,y,box}=point(event),{left,right,top,bottom}=draft.slice;
   const entries={left:Math.abs(x-left)*box.width/source.width,right:Math.abs(x-(source.width-right))*box.width/source.width,top:Math.abs(y-top)*box.height/source.height,bottom:Math.abs(y-(source.height-bottom))*box.height/source.height};
   const choices=activeGuides().map(name=>[name,entries[name]]).sort((a,b)=>a[1]-b[1]);
   if(choices[0]&&choices[0][1]<=14){guide=choices[0][0];canvas.setPointerCapture(event.pointerId);event.preventDefault();}
  });
  canvas.addEventListener('pointermove',event=>{if(!guide)return;const {x,y}=point(event),axis=['left','right'].includes(guide),opposite={left:'right',right:'left',top:'bottom',bottom:'top'}[guide],extent=axis?source.width:source.height;
   const position=guide==='left'?x:guide==='right'?source.width-x:guide==='top'?y:source.height-y;
   const other=Number(node(opposite).value)||1,base=axis?draft.size.width:draft.size.height,[rw,rh]=windowDimensions(draft),rendered=axis?rw:rh;
   const limit=Math.floor(Math.min(extent,base,rendered)-other-1);if(limit<1)return;
   node(guide).value=String(Math.max(1,Math.min(limit,Math.round(position))));schedule();
  });
  canvas.addEventListener('lostpointercapture',()=>{guide=null;});canvas.addEventListener('pointerup',()=>{guide=null;});
  ensureMode();draw();
 }
 async function openSourceEditor(conversion=null){
  const currentDocument=state.doc;
  const e=conversion?.entry||normalized().find(item=>item.key===selected);if(!e||e.group==='animation')return;
  const isButton=['button','toggle button'].includes(e.group);
  const normalButton=e.group==='button';
  const baseVariants=normalButton?['idle','on push']:e.group==='toggle button'?['off','on']:['single'];
  const repeatVariants=normalButton?baseVariants.map(v=>v+BUTTON_REPEAT_SUFFIX):[];
  const rightVariants=normalButton?baseVariants.map(v=>v+BUTTON_RIGHT_SUFFIX):[];
  let repeatEnabled=normalButton&&Object.hasOwn(e.item,'repeat_width');
  let scaleEnabled=normalButton&&Object.hasOwn(e.item,'press_scale');
  let editingState=baseVariants[0];
  const legacyEdge=normalButton&&baseVariants.some(v=>e.item.state?.[v]?.edge_layout?.mode==='both');
  const edgeLayouts=new Map(baseVariants.map(v=>[v,clone(e.item.state?.[v]?.edge_layout||{mode:'left'})]));
  const baseOf=v=>v.split(':')[0];
  const partSuffix=v=>v.slice(baseOf(v).length);
  function activeVariants(){const states=scaleEnabled?['idle']:baseVariants;return repeatEnabled?states.flatMap(v=>[v,...(edgeLayouts.get(v).mode==='separate'?[v+BUTTON_RIGHT_SUFFIX]:[]),v+BUTTON_REPEAT_SUFFIX]):states;}
  let variants=activeVariants();
  function partLabel(v){if(!repeatEnabled)return 'ボタン画像';if(partSuffix(v)===BUTTON_REPEAT_SUFFIX)return '中央・反復';if(partSuffix(v)===BUTTON_RIGHT_SUFFIX)return '右端';return ({left:'左端（右端は反転）',right:'右端（左端は反転）',separate:'左端',both:'左右一体画像'}[edgeLayouts.get(baseOf(v)).mode]);}
  function variantLabels(){return normalButton?Object.fromEntries(activeVariants().map(v=>[v,`${STATE_LABELS[baseOf(v)]}・${partLabel(v)}`])):STATE_LABELS;}
  function counterpart(v){const base=baseOf(v);return (baseVariants.find(k=>k!==base)||base)+partSuffix(v);}
  function initial(v){const base=baseOf(v),original=sourceRecord(e,base)||{};const src=partSuffix(v)===BUTTON_REPEAT_SUFFIX?(original.repeat||original):partSuffix(v)===BUTTON_RIGHT_SUFFIX?(original.edge_layout?.mode==='separate'?original.edge_layout.right:original):original;return {
   kind:src.source?.type==='plist_sprite'?'atlas':'image',
   file:String(src.file||'').replace(/^\.\//,''),plist:String(src.source?.plist||'').replace(/^\.\//,''),
   sprite:String(src.source?.sprite||''),texture:src.source?.texture||'',uv:clone(src.uv||{u0:0,v0:0,u1:1,v1:1}),rect:null};}
  const drafts=new Map([...baseVariants,...repeatVariants,...rightVariants].map(v=>[v,initial(v)]));
  const initialScalePercent=Number(((Object.hasOwn(e.item,'press_scale')?buttonPressScale(e.item):BUTTON_DEFAULT_PRESS_SCALE)*100).toPrecision(15));
  function edgeControls(v,i){
   const layout=edgeLayouts.get(v),prefix=`source-edge-${i}`;
   return `<div class="scene-edge-state" id="${prefix}-panel" ${i===0?'':'hidden'}><div class="scene-fields"><div class="field"><label for="${prefix}-mode">端画像の収録方式</label><select id="${prefix}-mode">${labeledOpt(['left','right','separate',...(legacyEdge?['both']:[])],layout.mode,{left:'左端のみ（右端を反転生成）',right:'右端のみ（左端を反転生成）',separate:'左端と右端を別々に指定（別UV）',both:'左右一体画像（既存データ用）'})}</select></div><div class="field" id="${prefix}-left-field" ${layout.mode==='both'?'':'hidden'}><label for="${prefix}-left">左端の幅（px）</label><input id="${prefix}-left" type="number" min="1" max="${BUTTON_MAX_WIDTH}" step="1" value="${esc(layout.left??'')}"></div><div class="field" id="${prefix}-right-field" ${layout.mode==='both'?'':'hidden'}><label for="${prefix}-right">右端の幅（px）</label><input id="${prefix}-right" type="number" min="1" max="${BUTTON_MAX_WIDTH}" step="1" value="${esc(layout.mode==='both'?layout.right??'':'')}"></div></div><button type="button" class="btn mini secondary" id="${prefix}-half" ${layout.mode==='both'?'':'hidden'}>選択した端画像を左右に均等分割</button></div>`;
  }
  let appearancePreviewRevision=0, scheduleButtonPreview=()=>{};
  let variant=variants[0],info=null,fullImage=null,loadRequestId=0,cropRequestId=0,
      atlasRequestId=0,drag=null,forceDraw=false,lastInput='pixel',uvZoom=1,fieldsPending=false,fieldsValid=true;
  const markup=`<div class="scene-source-editor${normalButton?' button-ux-editor':''}">
   ${normalButton?`<div class="scene-button-appearance"><section class="button-ux-section"><h3>1. ボタンの構成</h3><div class="scene-fields"><div class="field"><label for="source-button-layout">画像構成</label><select id="source-button-layout">${labeledOpt(['single','repeat'],repeatEnabled?'repeat':'single',{single:'1枚の画像・UV',repeat:'可変長（端＋中央の反復）'})}</select></div><div class="field" id="source-button-width-field" ${repeatEnabled?'':'hidden'}><label for="source-button-width">完成幅（px）</label><input type="number" id="source-button-width" min="1" max="${BUTTON_MAX_WIDTH}" step="1" value="${esc(e.item.repeat_width??BUTTON_DEFAULT_WIDTH)}"></div><div class="field"><label for="source-button-press">押下時の見た目</label><select id="source-button-press">${labeledOpt(['image','scale'],scaleEnabled?'scale':'image',{image:'別の画像に切り替える',scale:'通常画像を縮小する'})}</select></div><div class="field" id="source-button-scale-field" ${scaleEnabled?'':'hidden'}><label for="source-button-scale">押下倍率（%）</label><input type="number" id="source-button-scale" min="2" max="100" step="any" value="${esc(initialScalePercent)}"></div></div><p class="muted" id="source-button-scale-help" ${scaleEnabled?'':'hidden'}>通常画像だけ設定します。保存時に押下中へ自動反映します。</p></section>
   <section class="button-ux-section"><h3>2. 編集する画像を選ぶ</h3><div id="source-button-states" class="button-ux-states" role="group" aria-label="ボタンの状態"><button type="button" class="btn secondary" data-source-state="idle">押下前（通常）</button><button type="button" class="btn secondary" data-source-state="on push">押下中</button></div><div id="source-button-edge-fields" ${repeatEnabled?'':'hidden'}>${baseVariants.map(edgeControls).join('')}<p id="source-button-repeat-help" class="muted"></p></div><div id="source-button-parts" class="button-ux-parts" role="group" aria-label="編集する画像部品"></div><button type="button" class="btn mini secondary" id="source-button-copy" ${scaleEnabled?'hidden':''}>通常の画像一式を押下中にコピー</button></section>
   <section class="button-ux-section button-ux-result"><div class="button-ux-heading"><h3>完成プレビュー</h3><button type="button" class="btn mini secondary" id="source-button-preview">更新</button></div><p class="uv-dialog-error" id="source-button-error" role="alert"></p><div id="source-button-preview-area" hidden><div class="scene-button-preview-pair"><div><small>押下前</small><div class="scene-button-preview-box"><img id="source-button-preview-idle" alt="通常時の完成画像"></div></div><div><small>押下中</small><div class="scene-button-preview-box"><img id="source-button-preview-active" alt="押下時の完成画像"></div></div></div><p id="source-button-preview-size" class="muted" role="status"></p></div><p id="source-button-preview-status" class="muted" role="status">読み込み中…</p></section></div><div class="button-ux-material"><h3 id="source-button-edit-heading">3. 素材・UVを設定</h3><p class="muted" id="source-button-edit-help">フォルダーから画像を選択し、画像上で使用する範囲を指定します。</p><select id="source-variant" hidden aria-label="編集対象">${labeledOpt(variants,variant,variantLabels())}</select><button class="btn mini secondary" id="source-copy-left" type="button" hidden>左端と同じ画像から選ぶ</button>`:''}
   ${isButton&&!normalButton?`<div class="field uv-variant"><label for="source-variant">画像の状態</label><select id="source-variant">${labeledOpt(variants,variant,variantLabels())}</select></div>`:''}
   ${isButton?'<button class="btn mini secondary" id="source-state-copy" type="button">現在のUV範囲を他の状態へコピー</button>':''}
   <div class="field"><label>素材種類</label><select id="source-kind"><option value="image">画像（PNG/JPEG/WebP）</option>${PLIST_GROUPS.has(e.group)?'<option value="atlas">plistのスプライト</option>':''}</select></div>
   <div id="source-image-fields"><div class="field"><label for="source-image">画像ファイル（フォルダー別）</label>${folderSelectorMarkup('source-image')}<small id="source-image-selected" class="muted" role="status"></small></div>
    <div class="uv-workspace"><div class="uv-image-area"><div class="uv-instruction">枠の中：移動 ／ 角・辺：サイズ変更 ／ 枠の外：範囲を作成</div>
     <div class="uv-canvas-viewport" id="source-uv-viewport"><canvas id="source-uv-canvas" aria-label="UV範囲を直接編集" tabindex="0"></canvas></div>
     <div class="uv-tools"><span id="source-image-size"></span><button class="btn mini secondary" id="source-uv-zoom-out" type="button" aria-label="画像を縮小">−</button><button class="btn mini secondary" id="source-uv-zoom-fit" type="button">全体表示</button><button class="btn mini secondary" id="source-uv-zoom-in" type="button" aria-label="画像を拡大">＋</button><span id="source-uv-zoom-label">100%</span></div>
     <div class="uv-tools"><button class="btn mini secondary" id="source-uv-redraw" type="button">範囲を描き直す</button><button class="btn mini secondary" id="source-uv-reset" type="button">全範囲</button></div></div>
    <div class="uv-settings"><div class="uv-group-title">ピクセル範囲（整数）</div>
     <div class="uv-instruction">数値・項目名でホイール操作すると1px単位で調整できます。</div>
     <div class="scene-fields uv-fields">${[['x','X'],['y','Y'],['w','幅'],['h','高さ']].map(([k,l])=>field('source-pixel-'+k,l,0,'number','step="1"')).join('')}</div>
     <button class="btn mini secondary" id="source-pixel-apply" type="button">ピクセル値を反映</button>
     ${normalButton?'<details id="source-advanced-uv"><summary>正規化UVで指定（詳細設定）</summary>':'<div class="uv-group-title">正規化UV（0〜1）</div>'}
     <div class="scene-fields uv-fields">${[['u0','U開始'],['v0','V開始'],['u1','U終了'],['v1','V終了']].map(([k,l])=>field('source-'+k,l,0,'number','step="any" min="0" max="1"')).join('')}</div>
     <button class="btn mini secondary" id="source-uv-apply" type="button">UV値を反映</button>${normalButton?'</details>':''}
     <div class="uv-group-title">選択範囲のプレビュー</div>
     <div class="scene-source-preview"><img id="source-preview" alt="切り出し範囲のプレビュー"><span id="source-preview-error" role="status"></span></div>
    </div></div></div>
   <div id="source-atlas-fields"><div class="field"><label for="source-plist">plist（フォルダー別）</label>${folderSelectorMarkup('source-plist')}<small id="source-plist-selected" class="muted" role="status"></small></div>
    <div class="field"><label>スプライト</label><select id="source-sprite"></select></div>
    <div class="scene-source-preview"><img id="source-atlas-preview-image" alt="plistスプライトのプレビュー"><span id="source-atlas-error" role="status"></span></div></div>
   <div class="uv-dialog-error" id="source-modal-error" role="alert"></div>${normalButton?'</div>':''}</div>`;
  const conversionMarkup=conversion?conversion.description+`<div class="field"><label for="source-convert-se">操作時SE</label><select id="source-convert-se">${soundOptions('')}</select></div><p class="muted">両状態の初期画像は変換元と同じです。画像の状態を切り替えて個別に設定できます。</p>`:'';
  async function collectReplacements(commit=true){
   if(commit&&node('source-kind').value==='image' && !(await applyCurrentFields()))return false;
   if(commit&&!saveCurrentDraft())return false;
   // A state switch does not overwrite another state's UV selection.
   const replacements={};
   for(const v of [...variants]){const d=clone(drafts.get(v));
    if(d.kind==='atlas'){
     if(!d.plist||!d.sprite){throw Error(`${variantLabels()[v]||v}：plistとSpriteを選択してください。`);}
     // The legacy Scene v2 format records whether an atlas texture is
     // embedded or external. Resolve this from the actual plist, not a guess.
     const atlas=await api('/api/atlas/open',{path:d.plist},{quiet:!commit});
     if(!atlas.frames?.some(frame=>frame.name===d.sprite)){
      throw Error(`${variantLabels()[v]||v}：指定したSpriteがplistに存在しません。`);
     }
     replacements[v]={source:{type:'plist_sprite',plist:'./'+d.plist,
      sprite:d.sprite,texture:atlas.texture_mode}};
    }else{
     if(!d.file||!d.uv){throw Error(`${variantLabels()[v]||v}：画像とUVを確認してください。`);}
     const canonical=await api('/api/scene/uv',{action:'from_uv',file:'./'+d.file,uv:d.uv},{quiet:!commit});
     replacements[v]={file:'./'+d.file,uv:canonical.uv};
    }
   }
   return replacements;
  }
  function buttonCandidate(replacements){
   const candidate=clone(e.item);
   const width=Number(node('source-button-width').value),scale=Number(node('source-button-scale').value)/100;
   delete candidate.repeat_width;delete candidate.press_scale;
   if(repeatEnabled){
    if(!Number.isSafeInteger(width)||width<1||width>BUTTON_MAX_WIDTH)throw Error('基本幅は1〜8192の整数で指定してください。');
    candidate.repeat_width=width;
   }
   if(scaleEnabled){
    if(Number.isNaN(clock().button_press_scale(scale)))throw Error('押下倍率は2〜100%で指定してください。');
    candidate.press_scale=Object.hasOwn(e.item,'press_scale')&&Number(node('source-button-scale').value)===initialScalePercent?e.item.press_scale:scale;
   }
   for(const v of scaleEnabled?['idle']:baseVariants){
    const target=candidate.state[v]||{};
    for(const k of ['file','uv','source','repeat','edge_layout'])delete target[k];
    Object.assign(target,replacements[v]);
    if(repeatEnabled){
     target.repeat=replacements[v+BUTTON_REPEAT_SUFFIX];
     const layout=edgeLayouts.get(v);
     if(layout.mode==='both'){
      const {left,right}=layout;
      if(![left,right].every(n=>Number.isSafeInteger(n)&&n>=1&&n<=BUTTON_MAX_WIDTH))throw Error(`${STATE_LABELS[v]}：左右の端幅は1〜8192の整数で指定してください。`);
      target.edge_layout={mode:'both',left,right};
     }else if(layout.mode==='right')target.edge_layout={mode:'right'};
     else if(layout.mode==='separate')target.edge_layout={mode:'separate',right:replacements[v+BUTTON_RIGHT_SUFFIX]};
    }
    candidate.state[v]=target;
   }
   if(scaleEnabled){const target=candidate.state['on push']||{};for(const k of ['file','uv','source','repeat','edge_layout'])delete target[k];Object.assign(target,clone(Object.fromEntries(Object.entries(candidate.state.idle).filter(([k])=>['file','uv','source','repeat','edge_layout'].includes(k)))));candidate.state['on push']=target;}
   return candidate;
  }
  async function renderButtonCandidate(candidate){
   // Validate BOTH state references, even when press_scale currently ignores one.
   const imagesOnly={...candidate};delete imagesOnly.press_scale;
   const normal=await api('/api/scene/image',{group:'button',entry:imagesOnly,state:'normal'},{quiet:true});
   const pressed=Object.hasOwn(candidate,'press_scale')?normal:await api('/api/scene/image',{group:'button',entry:imagesOnly,state:'active'},{quiet:true});
   return [normal,Object.hasOwn(candidate,'press_scale')?normal:pressed];
  }
  modal(conversion?'要素の種別を変更':normalButton?'ボタンの画像設定':'素材・UVを編集',conversionMarkup+markup,async host=>{
   let replacements;try{replacements=await collectReplacements();}catch(error){showError(error.message);return false;}if(!replacements)return false;
   if(normalButton){
    try{
     const candidate=buttonCandidate(replacements);
     if(repeatEnabled||Object.hasOwn(candidate,'press_scale'))await renderButtonCandidate(candidate);
     if(state.doc!==currentDocument||state.route!=='scene')return false;
     if(conversion){const se=host.querySelector('#source-convert-se').value;if(se)candidate.se=se;return conversion.onApply(candidate);}
     mutate(doc=>{groupData(doc,e.group)[e.name]=candidate;});return true;
    }catch(error){showError(error.message);return false;}
   }
   if(conversion){
    const record=clone(e.item);record.state=Object.fromEntries(variants.map(v=>[v,replacements[v]]));
    const se=host.querySelector('#source-convert-se').value;if(se)record.se=se;
    return conversion.onApply(record);
   }
   if(e.group==='window'){const candidate={...e.item};delete candidate.source;delete candidate.file;delete candidate.uv;Object.assign(candidate,replacements.single);await api('/api/scene/image',{group:'window',entry:candidate});}
   mutate(doc=>{const record=groupData(doc,e.group)[e.name];
    for(const v of variants){const target=isButton?record.state[v]:record;
     delete target.source;delete target.file;delete target.uv;Object.assign(target,replacements[v]);}
   });return true;
  },conversion?'変換':'適用');
  const host=$('#modal-host');
  host.querySelector('.dialog').classList.add('uv-dialog');
  const sourceDialog=host.querySelector('.dialog');
  const node=id=>sourceDialog.querySelector('#'+id);
  const canvas=node('source-uv-canvas'),ctx=canvas.getContext('2d');
  const rectKeys=['x','y','w','h'],uvKeys=['u0','v0','u1','v1'];
  function showError(message){for(const key of ['source-preview-error','source-atlas-error','source-modal-error','source-button-error']){const label=node(key);if(label)label.textContent=message;}}
  function clearError(){showError('');}
  function formRect(){return Object.fromEntries(rectKeys.map(k=>{const v=node('source-pixel-'+k).value.trim();return [k,v===''?null:Number(v)];}));}
  function formUV(){return Object.fromEntries(uvKeys.map(k=>{const v=node('source-'+k).value.trim();return [k,v===''?null:Number(v)];}));}
  function fillFields(result){
   const changed=fieldsPending||!fieldsValid||JSON.stringify(drafts.get(variant).uv)!==JSON.stringify(result.uv);fieldsPending=false;fieldsValid=true;
   if(normalButton&&changed){appearancePreviewRevision++;scheduleButtonPreview();}
   for(const k of rectKeys)node('source-pixel-'+k).value=result.rect[k];
   for(const k of uvKeys)node('source-'+k).value=result.uv[k];
   if(info){info.rect=result.rect;info.uv=result.uv;}
   const draft=drafts.get(variant);draft.rect={...result.rect};draft.uv={...result.uv};
   clearError();drawCanvas();refreshCrop();if(normalButton)updatePartSummary(variant);
  }
  function saveCurrentDraft(){
   const d=drafts.get(variant);
   if(d.kind==='atlas'){const sprite=node('source-sprite').value;if(sprite)d.sprite=sprite;}
   else {if(info){d.rect={...info.rect};d.uv={...info.uv};}}
   return true;
  }
  function updateRect(action,value){
   if(!info){showError('元画像の読み込みが完了していません。');return false;}
   fieldsPending=true;
   try{
    const pixels=action==='from_pixels',core=clock();
    const values=(pixels?rectKeys:uvKeys).map(key=>value[key]);
    if(!values.every(Number.isFinite)||!core.preview_uv_convert(info.width,info.height,Number(pixels),...values))
     throw Error('UV範囲は元画像に収まる正の幅・高さで指定してください。');
    const read=(keys,offset)=>Object.fromEntries(keys.map((key,index)=>[key,core.preview_uv_value(index+offset)]));
    fillFields({rect:read(rectKeys,0),uv:read(uvKeys,4)});return true;
   }catch(error){
    fieldsPending=false;fieldsValid=false;showError(error.message);if(normalButton){appearancePreviewRevision++;scheduleButtonPreview();}
    return false;
   }
  }
  async function applyCurrentFields(){
   return lastInput==='uv'?updateRect('from_uv',formUV()):updateRect('from_pixels',formRect());
  }
  async function refreshCrop(){
   if(!info || !node('source-preview') || node('source-kind').value!=='image')return;
   const generation=++cropRequestId;
   try{
    const result=await api('/api/scene/image',{group:'image',entry:{file:'./'+drafts.get(variant).file,uv:info.uv}});
    if(generation===cropRequestId&&sourceDialog.isConnected){const preview=node('source-preview');preview.src=result.image;if(normalButton){const factor=Math.min(6,Math.max(1,preview.parentElement.clientWidth-16)/result.width,76/result.height);preview.style.width=`${result.width*factor}px`;preview.style.height=`${result.height*factor}px`;}}
   }catch(error){if(generation===cropRequestId)showError(error.message);}
  }
  const handles=rect=>{const {x,y,w,h}=rect;return {
   nw:[x,y],n:[x+w/2,y],ne:[x+w,y],e:[x+w,y+h/2],se:[x+w,y+h],
   s:[x+w/2,y+h],sw:[x,y+h],w:[x,y+h/2]};};
  function uvProjection(left,top,width,height){
   const core=clock();
   core.preview_uv_projection(info.width,info.height,left,top,width,height);
   return core;
  }
  function projectUv(core,x,y){return [core.preview_uv_project(x,y,0),core.preview_uv_project(x,y,1)];}
  function sizeCanvas(){
   if(!info)return;
   const viewport=node('source-uv-viewport');
   if(!viewport)return;
   const maxWidth=Math.max(40,viewport.clientWidth-24), maxHeight=Math.max(40,viewport.clientHeight-24);
   const factor=Math.min(maxWidth/canvas.width,maxHeight/canvas.height)*uvZoom;
   canvas.style.width=`${Math.max(1,Math.round(canvas.width*factor))}px`;
   canvas.style.height=`${Math.max(1,Math.round(canvas.height*factor))}px`;
   node('source-uv-zoom-label').textContent=`${Math.round(uvZoom*100)}%`;
   drawCanvas();
  }
  function drawCanvas(){
   if(!info||!fullImage)return;
   ctx.clearRect(0,0,canvas.width,canvas.height);
   ctx.imageSmoothingEnabled=!normalButton;ctx.drawImage(fullImage,0,0,canvas.width,canvas.height);
   const projection=uvProjection(0,0,canvas.width,canvas.height);
   const {x,y,w,h}=info.rect,[left,top]=projectUv(projection,x,y),[right,bottom]=projectUv(projection,x+w,y+h);
   ctx.fillStyle='rgba(7,15,28,0.52)';
   ctx.fillRect(0,0,canvas.width,top);ctx.fillRect(0,bottom,canvas.width,canvas.height-bottom);
   ctx.fillRect(0,top,left,bottom-top);ctx.fillRect(right,top,canvas.width-right,bottom-top);
   const scale=canvas.width/Math.max(1,canvas.getBoundingClientRect().width);
   const line=normalButton?Math.max(.5,1.5*scale):2;ctx.lineWidth=line;ctx.strokeStyle='#ffc56d';if(normalButton)ctx.strokeRect(left,top,Math.max(1,right-left),Math.max(1,bottom-top));else ctx.strokeRect(left+1,top+1,Math.max(1,right-left-2),Math.max(1,bottom-top-2));
   const radius=normalButton?Math.max(.5,4*scale):Math.max(4,Math.min(20,5*scale));
   for(const [px,py] of Object.values(handles(info.rect))){const [hx,hy]=projectUv(projection,px,py);
    ctx.fillStyle='#ffcd82';ctx.fillRect(hx-radius,hy-radius,2*radius,2*radius);
    ctx.strokeStyle='#543215';ctx.strokeRect(hx-radius,hy-radius,2*radius,2*radius);}
  }
  function eventPixel(event){
   const box=canvas.getBoundingClientRect(),core=uvProjection(box.left,box.top,box.width,box.height);
   return [core.preview_uv_pointer(event.clientX,event.clientY,0),core.preview_uv_pointer(event.clientX,event.clientY,1)];
  }
  function locateHandle(event){
   const box=canvas.getBoundingClientRect(),r=info.rect;
   const projection=uvProjection(box.left,box.top,box.width,box.height);
   for(const [name,p] of Object.entries(handles(r))){
    const [px,py]=projectUv(projection,...p);
    if(Math.abs(event.clientX-px)<=11 && Math.abs(event.clientY-py)<=11)return name;
   }
   const [x,y]=eventPixel(event);
   if(x>=r.x&&x<=r.x+r.w&&y>=r.y&&y<=r.y+r.h)return 'move';
   return 'draw';
  }
  canvas.addEventListener('pointerdown',event=>{
   if(event.button!==0||!info)return;
   drag={id:event.pointerId,mode:forceDraw?'draw':locateHandle(event),start:eventPixel(event),
     rect:{...info.rect}};forceDraw=false;canvas.setPointerCapture(event.pointerId);
  });
  canvas.addEventListener('pointermove',event=>{
   if(!info)return;
   if(!drag){canvas.style.cursor=locateHandle(event)==='move'?'move':'crosshair';return;}
   if(drag.id!==event.pointerId)return;
   const [x,y]=eventPixel(event),[sx,sy]=drag.start,{mode,rect:r}=drag;
   let left=r.x,top=r.y,right=r.x+r.w,bottom=r.y+r.h;
   if(mode==='move'){
    left=Math.max(0,Math.min(info.width-r.w,r.x+x-sx));top=Math.max(0,Math.min(info.height-r.h,r.y+y-sy));right=left+r.w;bottom=top+r.h;
   }else if(mode==='draw'){
    left=Math.min(sx,x);top=Math.min(sy,y);right=Math.max(sx,x);bottom=Math.max(sy,y);
    if(left===right){right=Math.min(info.width,left+1);left=Math.max(0,right-1);}
    if(top===bottom){bottom=Math.min(info.height,top+1);top=Math.max(0,bottom-1);}
   }else{
    if(mode.includes('w'))left=Math.min(x,right-1);
    if(mode.includes('e'))right=Math.max(x,left+1);
    if(mode.includes('n'))top=Math.min(y,bottom-1);
    if(mode.includes('s'))bottom=Math.max(y,top+1);
   }
   if(right-left<1||bottom-top<1)return;
   info.rect={x:left,y:top,w:right-left,h:bottom-top};
   for(const k of rectKeys)node('source-pixel-'+k).value=info.rect[k];
   drawCanvas();
  });
  async function endDrag(event){if(!drag||drag.id!==event.pointerId)return;drag=null;
   if(canvas.hasPointerCapture(event.pointerId))canvas.releasePointerCapture(event.pointerId);
   lastInput='pixel';await updateRect('from_pixels',info.rect);
  }
  canvas.addEventListener('pointerup',endDrag);
  canvas.addEventListener('pointercancel',event=>{if(!drag)return;info.rect=drag.rect;drag=null;drawCanvas();fillFields({...info,rect:info.rect});});
  async function loadImage(uvOverride){
   const file=drafts.get(variant).file;
   const thisRequest=++loadRequestId;
   info=null;fullImage=null;drag=null;
   node('source-image-size').textContent='';
   if(!file){showError('画像ファイルがありません。');return;}
   fieldsPending=true;ctx.clearRect(0,0,canvas.width,canvas.height);node('source-preview').removeAttribute('src');showError('画像を読み込んでいます…');
   try{
    const d=drafts.get(variant),uv=uvOverride||d.uv||{u0:0,v0:0,u1:1,v1:1};
    const result=await api('/api/scene/uv',{action:'load',file:'./'+file,uv});
    if(thisRequest!==loadRequestId)return;
    const image=new Image();image.src=result.image;await image.decode();
    if(thisRequest!==loadRequestId)return;
    fullImage=image;info=result;uvZoom=1;
    const overlayScale=normalButton?Math.max(1,512/Math.max(result.preview_width,result.preview_height)):1;
    canvas.width=Math.max(1,Math.round(result.preview_width*overlayScale));canvas.height=Math.max(1,Math.round(result.preview_height*overlayScale));
    node('source-image-size').textContent=`元画像 ${result.width} × ${result.height} px`;
    sizeCanvas();fillFields(result);
   }catch(error){if(thisRequest===loadRequestId){info=null;fullImage=null;fieldsPending=false;fieldsValid=false;showError(error.message);if(normalButton){appearancePreviewRevision++;scheduleButtonPreview();}}}
  }
  async function updateSprites(){
   const d=drafts.get(variant),sel=node('source-sprite'),plist=drafts.get(variant).plist;
   const generation=++atlasRequestId;sel.replaceChildren();node('source-atlas-preview-image').removeAttribute('src');
   if(!plist)return;
   try{const result=await api('/api/atlas/open',{path:plist});if(generation!==atlasRequestId)return;
    const names=result.frames.map(f=>f.name);
    sel.innerHTML=names.map(name=>`<option value="${esc(name)}">${esc(name)}</option>`).join('');
    // Do not silently substitute the first sprite for a missing saved key.
    if(d.sprite&&!names.includes(d.sprite))sel.add(new Option(d.sprite+'（見つかりません）',d.sprite),0);
    sel.value=d.sprite||names[0]||'';
    d.sprite=sel.value;refreshAtlas();if(normalButton){renderButtonNavigation();appearancePreviewRevision++;scheduleButtonPreview();}
   }catch(error){if(generation===atlasRequestId)showError(error.message);}
  }
  async function refreshAtlas(){
   const generation=++atlasRequestId,plist=drafts.get(variant).plist,sprite=node('source-sprite').value;
   node('source-atlas-preview-image').removeAttribute('src');
   if(!plist||!sprite)return;
   try{const result=await api('/api/scene/image',{group:'image',entry:{source:{type:'plist_sprite',plist:'./'+plist,sprite}}});
    if(generation===atlasRequestId)node('source-atlas-preview-image').src=result.image;
   }catch(error){if(generation===atlasRequestId)showError(error.message);}
  }
  // Use the same directory endpoint and markup as new element placement.
  // Browsing is separate from the assigned file, so filtering or entering an empty
  // directory never changes the draft or discards its UV coordinates.
  function makeSourceBrowser(id,kind,key){
   const select=node(id),wrap=select.closest('.scene-folder-browser'),filter=wrap.querySelector('[data-dir-filter]'),
     folders=wrap.querySelector('[data-dir-folders]'),current=wrap.querySelector('[data-dir-current]'),
     up=wrap.querySelector('[data-dir-up]'),count=wrap.querySelector('[data-dir-count]');
   filter.id=id+'-filter';count.id=id+'-count';
   let directory='assets',listed=null,generation=0;
   const selected=()=>drafts.get(variant)[key];
   const parent=path=>path.split('/').slice(0,-1).join('/')||'assets';
   function selectionLabel(){const path=selected();node(id+'-selected').textContent=path?`設定中：${path}`:'素材を選択してください。';}
   function paint(){
    if(!listed)return;
    const query=filter.value.trim().toLocaleLowerCase(),path=selected();
    const matches=listed.files.filter(f=>f.name.toLocaleLowerCase().includes(query));
    select.replaceChildren();
    for(const f of matches)select.add(new Option(f.name,f.path));
    if(path&&parent(path)===directory&&!listed.files.some(f=>f.path===path)&&(!query||path.split('/').pop().toLocaleLowerCase().includes(query)))select.add(new Option(path.split('/').pop()+'（見つかりません）',path));
    select.value=path||'';
    count.textContent=`${listed.directories.length}フォルダー / ${matches.length}素材`;
    selectionLabel();
   }
   async function navigate(next,persist=false){
    const ticket=++generation,requestedVariant=variant;
    listed=null;directory=next;filter.value='';current.textContent=next;current.title=next;up.disabled=next==='assets';
    count.textContent='フォルダーを読み込み中…';folders.replaceChildren();select.replaceChildren();selectionLabel();
    try{
     const result=await api('/api/scene/folder?kind='+encodeURIComponent(kind)+'&directory='+encodeURIComponent(next),undefined,{quiet:true});
     if(ticket!==generation||requestedVariant!==variant||!select.isConnected)return;
     directory=result.directory;listed=result;current.textContent=directory;up.disabled=directory==='assets';
     for(const entry of result.directories){const button=document.createElement('button');button.type='button';button.className='btn mini secondary';button.textContent=entry.name+'/';button.dataset.openDir=entry.path;button.title=entry.path;button.onclick=()=>attempt(()=>navigate(entry.path,true));folders.append(button);}
     paint();
     if(persist){state.sceneAssetDirectory=directory;api('/api/ui/preferences',{scene_asset_directory:directory}).catch(error=>notice(error.message,true));}
    }catch(error){
     if(ticket!==generation||requestedVariant!==variant||!select.isConnected)return;
     if(next!=='assets'){await navigate('assets');return;}
     count.textContent=error.message;
    }
   }
   filter.oninput=paint;up.onclick=()=>{if(directory!=='assets')attempt(()=>navigate(parent(directory),true));};
   return {sync:()=>navigate(selected()?parent(selected()):state.sceneAssetDirectory||'assets'),selectionLabel};
  }
  const imageBrowser=makeSourceBrowser('source-image','image','file'),atlasBrowser=makeSourceBrowser('source-plist','atlas','plist');
  function partSummary(v){const d=drafts.get(v);if(d.kind==='atlas')return d.sprite||'未設定';if(!d.file)return '未設定';const rect=d.rect,uv=d.uv;return `${d.file.split('/').pop()}${rect?` ／ ${rect.w}×${rect.h}px (${rect.x}, ${rect.y})`:uv?` ／ UV (${Number(uv.u0.toFixed(3))}, ${Number(uv.v0.toFixed(3))}) → (${Number(uv.u1.toFixed(3))}, ${Number(uv.v1.toFixed(3))})`:''}`;}
  function updatePartSummary(v){const detail=[...node('source-button-parts').querySelectorAll('[data-source-part]')].find(b=>b.dataset.sourcePart===v)?.querySelector('small');if(detail)detail.textContent=partSummary(v);}
  function renderButtonNavigation(){
   if(!normalButton)return;
   editingState=baseOf(variant);
   const statePanel=node('source-button-states');statePanel.hidden=scaleEnabled;
   statePanel.querySelectorAll('[data-source-state]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.sourceState===editingState)));
   baseVariants.forEach((v,i)=>{node(`source-edge-${i}-panel`).hidden=v!==editingState;});
   node('source-button-copy').hidden=scaleEnabled;
   const mode=edgeLayouts.get(editingState).mode;
   node('source-button-repeat-help').textContent=({left:'左端と中央を設定します。右端は自動で反転します。',right:'右端と中央を設定します。左端は自動で反転します。',separate:'左端・右端・中央を順番に選び、それぞれのUVを指定します。',both:'既存の一体画像用：左右の端幅と中央画像を指定します。'}[mode]||'');
   const parts=node('source-button-parts'),focusedPart=parts.contains(document.activeElement)?document.activeElement.dataset.sourcePart:null;parts.replaceChildren();
   for(const v of variants.filter(v=>baseOf(v)===editingState)){
    const d=drafts.get(v),b=document.createElement('button');b.type='button';b.className='btn secondary button-ux-part';b.dataset.sourcePart=v;b.setAttribute('aria-pressed',String(v===variant));
    const title=document.createElement('strong');title.textContent=partLabel(v);const detail=document.createElement('small');detail.textContent=partSummary(v);detail.title=d.kind==='atlas'?d.plist:d.file;
    b.append(title,detail);b.onclick=()=>selectButtonVariant(v);parts.append(b);if(focusedPart===v)b.focus({preventScroll:true});
   }
   node('source-button-edit-heading').textContent=`3. ${STATE_LABELS[editingState]}：${partLabel(variant)}を設定`;
  }
  function selectButtonVariant(v){if(v===variant)return;const select=node('source-variant');select.value=v;select.dispatchEvent(new Event('change'));}
  function syncVariant(){
   // Cancel stale loads and validation from the former state/image.
   ++loadRequestId;++cropRequestId;++atlasRequestId;
   const d=drafts.get(variant);
   node('source-kind').value=d.kind;
   node('source-image-fields').hidden=d.kind==='atlas';node('source-atlas-fields').hidden=d.kind!=='atlas';
   info=null;fullImage=null;drag=null;lastInput='pixel';fieldsPending=false;fieldsValid=true;clearError();ctx.clearRect(0,0,canvas.width,canvas.height);node('source-preview').removeAttribute('src');
   if(isButton)node('source-state-copy').disabled=!variants.includes(counterpart(variant));
   if(normalButton){node('source-state-copy').hidden=scaleEnabled||!variants.includes(counterpart(variant))||d.kind==='atlas';node('source-copy-left').hidden=partSuffix(variant)!==BUTTON_RIGHT_SUFFIX;renderButtonNavigation();}
   if(d.kind==='atlas'){atlasBrowser.sync();updateSprites();}else{imageBrowser.sync();loadImage();}
  }
  if(isButton)node('source-variant').onchange=async event=>{
   const requested=event.target.value,original=variant;
   // Switching a state is valid even while its image is being decoded.
   // Do not discard the user's selection merely because the old state has
   // not finished loading. The next load is guarded by loadRequestId.
   if(info&&node('source-kind').value==='image' && !(await applyCurrentFields())){
    if(variant===original)event.target.value=variant;
    return;
   }
   if(variant!==original)return;
   saveCurrentDraft();variant=requested;editingState=baseOf(variant);syncVariant();
  };
  node('source-kind').onchange=()=>{saveCurrentDraft();drafts.get(variant).kind=node('source-kind').value;
   syncVariant();};
  node('source-image').onchange=()=>{const file=node('source-image').value;if(!file)return;const oldUv=info?.uv;drafts.get(variant).file=file;imageBrowser.selectionLabel();
   ++cropRequestId;info=null;fullImage=null;loadImage(oldUv);};
  node('source-plist').onchange=()=>{const plist=node('source-plist').value;if(!plist)return;drafts.get(variant).plist=plist;atlasBrowser.selectionLabel();
   drafts.get(variant).sprite='';updateSprites();};
  node('source-sprite').onchange=()=>{drafts.get(variant).sprite=node('source-sprite').value;refreshAtlas();};
  if(isButton)node('source-state-copy').onclick=async()=>{
   if(node('source-kind').value!=='image'){showError('UV範囲のコピーは画像素材のみ対応しています。');return;}
   if(!(await applyCurrentFields()))return;
   saveCurrentDraft();
   const target=counterpart(variant),src=drafts.get(variant);
   if(!variants.includes(target))return;
   drafts.get(target).uv={...src.uv};drafts.get(target).rect=null;
   variant=target;editingState=baseOf(variant);node('source-variant').value=variant;syncVariant();
  };
  if(normalButton){
   let previewTimer;
   const invalidatePreview=()=>{appearancePreviewRevision++;scheduleButtonPreview();};
   async function captureDraft(){
    if(info&&node('source-kind').value==='image'&&!(await applyCurrentFields()))return false;
    return saveCurrentDraft();
   }
   function syncEdgeControls(v,i){
    const layout=edgeLayouts.get(v),prefix=`source-edge-${i}`;
    node(prefix+'-mode').value=layout.mode;
    for(const side of ['left','right']){
     node(prefix+'-'+side).value=layout.mode==='both'?layout[side]??'':'';
     node(prefix+'-'+side+'-field').hidden=layout.mode!=='both';
    }
    node(prefix+'-half').hidden=layout.mode!=='both';
   }
   node('source-copy-left').onclick=async()=>{
    if(partSuffix(variant)!==BUTTON_RIGHT_SUFFIX)return;
    if(!(await captureDraft()))return;
    drafts.set(variant,clone(drafts.get(baseOf(variant))));invalidatePreview();syncVariant();
   };
   function refreshVariantChoices(){
    variants=activeVariants();const before=variant;
    if(!variants.includes(variant))variant=variants.includes(baseOf(variant))?baseOf(variant):variants[0];
    node('source-variant').innerHTML=labeledOpt(variants,variant,variantLabels());
    node('source-state-copy').disabled=!variants.includes(counterpart(variant));
    if(before!==variant)syncVariant();else renderButtonNavigation();
   }
   node('source-button-states').querySelectorAll('[data-source-state]').forEach(b=>{b.onclick=()=>selectButtonVariant(b.dataset.sourceState);});
   baseVariants.forEach((v,i)=>{
    const prefix=`source-edge-${i}`;
    node(prefix+'-mode').onchange=async event=>{
     const previous=edgeLayouts.get(v).mode,next=event.target.value;
     if(!(await captureDraft())){event.target.value=previous;return;}
     const layout=edgeLayouts.get(v);layout.mode=next;
     if(next==='both'&&!Number.isSafeInteger(layout.right)){delete layout.right;delete layout.left;}
     syncEdgeControls(v,i);invalidatePreview();refreshVariantChoices();
    };
    for(const side of ['left','right'])node(prefix+'-'+side).oninput=event=>{
     edgeLayouts.get(v)[side]=event.target.value===''?null:Number(event.target.value);invalidatePreview();
    };
    node(prefix+'-half').onclick=async()=>{
     const control=node(prefix+'-half');control.disabled=true;
     try{
      if(!(await captureDraft()))return;
      const d=drafts.get(v),layout=edgeLayouts.get(v);
      const entry=d.kind==='atlas'?{source:{type:'plist_sprite',plist:'./'+d.plist,sprite:d.sprite}}:{file:'./'+d.file,uv:d.uv};
      const revision=appearancePreviewRevision;
      const image=await api('/api/scene/image',{group:'image',entry},{quiet:true});
      if(!control.isConnected||revision!==appearancePreviewRevision||layout.mode!=='both')return;
      if(image.width<2)throw Error('左右に分けるには端画像の幅が2px以上必要です。');
      layout.left=Math.floor(image.width/2);layout.right=image.width-layout.left;
      syncEdgeControls(v,i);invalidatePreview();clearError();
     }catch(error){if(control.isConnected)showError(error.message);}finally{if(control.isConnected)control.disabled=false;}
    };
   });
   node('source-button-layout').onchange=async event=>{
    const next=event.target.value==='repeat';
    if(!(await captureDraft())){event.target.value=repeatEnabled?'repeat':'single';return;}
    repeatEnabled=next;
    refreshVariantChoices();
    node('source-button-width-field').hidden=!next;node('source-button-repeat-help').hidden=!next;node('source-button-edge-fields').hidden=!next;
    invalidatePreview();syncVariant();
   };
   node('source-button-press').onchange=async event=>{
    const enabled=event.target.value==='scale';if(!(await captureDraft())){event.target.value=scaleEnabled?'scale':'image';return;}scaleEnabled=enabled;node('source-button-scale-field').hidden=!enabled;node('source-button-scale-help').hidden=!enabled;refreshVariantChoices();invalidatePreview();
   };
   node('source-button-width').oninput=invalidatePreview;node('source-button-scale').oninput=invalidatePreview;
   node('source-button-copy').onclick=async()=>{
    if(!(await captureDraft()))return;
    drafts.set('on push',clone(drafts.get('idle')));
    drafts.set('on push'+BUTTON_REPEAT_SUFFIX,clone(drafts.get('idle'+BUTTON_REPEAT_SUFFIX)));
    drafts.set('on push'+BUTTON_RIGHT_SUFFIX,clone(drafts.get('idle'+BUTTON_RIGHT_SUFFIX)));
    edgeLayouts.set('on push',clone(edgeLayouts.get('idle')));syncEdgeControls('on push',1);refreshVariantChoices();
    invalidatePreview();syncVariant();notice('押下前の素材一式を押下中へコピーしました。');
   };
   async function refreshButtonPreview(commit=false){
    const control=node('source-button-preview');if(!control.isConnected)return;clearTimeout(previewTimer);
    if(!commit&&drafts.get(variant).kind==='image'&&(fieldsPending||!fieldsValid)){node('source-button-preview-status').textContent=fieldsPending?'画像・UVの更新待ち…':'現在のUV入力を確認してください。';return;}
    if(commit)control.disabled=true;
    let revision=appearancePreviewRevision;
    try{
     const replacements=await collectReplacements(commit);if(!replacements)return;
     if(!commit&&revision!==appearancePreviewRevision)return;
     if(commit){clearTimeout(previewTimer);revision=appearancePreviewRevision;}
     const candidate=buttonCandidate(replacements);
     const [normal,active]=await renderButtonCandidate(candidate);
     if(!control.isConnected||revision!==appearancePreviewRevision)return;
     const idleImage=node('source-button-preview-idle'),activeImage=node('source-button-preview-active');
     // Common display factor preserves the relative size of both states.
     node('source-button-preview-area').hidden=false;
     const available=Math.max(1,Math.min(idleImage.parentElement.clientWidth,activeImage.parentElement.clientWidth)-8);
     const factor=Math.min(6,available/Math.max(normal.width,active.width),BUTTON_PREVIEW_MAX_WIDTH/Math.max(normal.width,active.width),Math.min(80,BUTTON_PREVIEW_MAX_HEIGHT)/Math.max(normal.height,active.height));
     for(const [image,result] of [[idleImage,normal],[activeImage,active]]){image.src=result.image;image.style.width=`${result.width*factor}px`;image.style.height=`${result.height*factor}px`;}
     activeImage.style.transform=`scale(${buttonPressScale(candidate)})`;
     node('source-button-preview-size').textContent=`押下前 ${normal.width} × ${normal.height}px ／ 押下中 ${Number((active.width*buttonPressScale(candidate)).toFixed(2))} × ${Number((active.height*buttonPressScale(candidate)).toFixed(2))}px（配置倍率適用前・プレビューは拡縮表示）`;
     node('source-button-preview-area').hidden=false;node('source-button-preview-status').textContent='';node('source-button-error').textContent='';
    }catch(error){if(control.isConnected&&revision===appearancePreviewRevision){node('source-button-error').textContent=error.message;node('source-button-preview-status').textContent='設定を確認してください。';node('source-button-preview-area').hidden=true;}}finally{if(commit&&control.isConnected)control.disabled=false;}
   }
   scheduleButtonPreview=()=>{clearTimeout(previewTimer);if(!node('source-button-preview')?.isConnected)return;node('source-button-preview-status').textContent='更新待ち…';previewTimer=setTimeout(()=>refreshButtonPreview(),350);};
   node('source-button-preview').onclick=()=>refreshButtonPreview(true);
   host.querySelector('.scene-source-editor').addEventListener('change',event=>{if(!event.target.closest('.scene-button-appearance')&&event.target.id!=='source-variant'){invalidatePreview();if(['source-image','source-plist','source-sprite','source-kind'].includes(event.target.id))renderButtonNavigation();}});
   scheduleButtonPreview();
  }
  node('source-uv-zoom-in').onclick=()=>{uvZoom=Math.min(8,uvZoom*1.5);sizeCanvas();};
  node('source-uv-zoom-out').onclick=()=>{uvZoom=Math.max(1,uvZoom/1.5);sizeCanvas();};
  node('source-uv-zoom-fit').onclick=()=>{uvZoom=1;sizeCanvas();};
  node('source-uv-viewport').addEventListener('wheel',event=>{
   if(!event.ctrlKey&&!event.altKey)return;
   event.preventDefault();uvZoom=Math.max(1,Math.min(8,uvZoom*(event.deltaY<0?1.25:0.8)));sizeCanvas();
  },{passive:false});
  node('source-uv-redraw').onclick=()=>{forceDraw=true;canvas.style.cursor='crosshair';clearError();};
  node('source-uv-reset').onclick=async()=>{if(info){lastInput='pixel';await updateRect('from_pixels',
    {x:0,y:0,w:info.width,h:info.height});}};
  node('source-pixel-apply').onclick=()=>{lastInput='pixel';updateRect('from_pixels',formRect());};
  node('source-uv-apply').onclick=()=>{lastInput='uv';updateRect('from_uv',formUV());};
  rectKeys.forEach(k=>{node('source-pixel-'+k).oninput=()=>{lastInput='pixel';fieldsPending=true;if(normalButton){appearancePreviewRevision++;scheduleButtonPreview();}};
   node('source-pixel-'+k).onchange=()=>updateRect('from_pixels',formRect());});
  uvKeys.forEach(k=>{node('source-'+k).oninput=()=>{lastInput='uv';fieldsPending=true;if(normalButton){appearancePreviewRevision++;scheduleButtonPreview();}};
   node('source-'+k).onchange=()=>updateRect('from_uv',formUV());});
  async function nudge(fieldName,direction){
   if(!info)return;
   if(!(await applyCurrentFields()))return;
   const r={...info.rect},iw=info.width,ih=info.height;
   switch(fieldName){
    case 'x':r.x=Math.max(0,Math.min(iw-r.w,r.x+direction));break;
    case 'y':r.y=Math.max(0,Math.min(ih-r.h,r.y+direction));break;
    case 'w':case 'u1':r.w=Math.max(1,Math.min(iw-r.x,r.w+direction));break;
    case 'h':case 'v1':r.h=Math.max(1,Math.min(ih-r.y,r.h+direction));break;
    case 'u0':{const right=r.x+r.w;r.x=Math.max(0,Math.min(right-1,r.x+direction));r.w=right-r.x;break;}
    case 'v0':{const bottom=r.y+r.h;r.y=Math.max(0,Math.min(bottom-1,r.y+direction));r.h=bottom-r.y;break;}
   }
   lastInput='pixel';await updateRect('from_pixels',r);
  }
  for(const k of [...rectKeys,...uvKeys]){
   const input=node(rectKeys.includes(k)?'source-pixel-'+k:'source-'+k);
   const label=host.querySelector(`label[for="${input.id}"]`);
   const wheel=event=>{event.preventDefault();nudge(k,event.deltaY<0?1:-1);};
   input.addEventListener('wheel',wheel,{passive:false});
   label?.addEventListener('wheel',wheel,{passive:false});
  }
  // Source bitmap may be scaled visually; rectangle coordinates stay original pixels.
  syncVariant();
 }
 function layerTree(entries){
  const assignments=new Map(),scroll=scrollGroups();
  for(const [name,group] of Object.entries(scroll))for(const ref of group.members||[]){
   if(!assignments.has(ref))assignments.set(ref,name);
  }
  const top=[];
  const inserted=new Set();
  // Put a group at the index of its first member, but keep the Scene v2
  // asset_order unchanged. A group is an editing-tree container only.
  for(const entry of entries){
   const name=assignments.get(entry.ref);
   if(name){
    if(!inserted.has(name)){top.push({kind:'scroll',name});inserted.add(name);}
   }else top.push({kind:'asset',entry});
  }
  for(const name of Object.keys(scroll))if(!inserted.has(name))top.push({kind:'scroll',name});
  return {top,assignments};
 }
 function updateLayerSelection(){
  const host=el('layers');if(!host)return;
  for(const row of host.querySelectorAll('[data-scene-row]')){
   const checked=selectedKeys.has(row.dataset.sceneRow);
   row.classList.toggle('active',checked);
   row.querySelector('[data-select-layer]').checked=checked;
   row.querySelector('[data-pick]').setAttribute('aria-pressed',String(checked));
  }
  const count=el('selection-count');if(!count)return;
  const listed=new Set(layerKeys()),outside=[...selectedKeys].filter(key=>!listed.has(key)).length;
  count.textContent=`${selectedKeys.size}件選択${outside?`（一覧外 ${outside}件）`:''} / ${readEntries().length}件`;
  el('select-listed').textContent=searchText.trim()?'検索結果を全選択':'全要素を選択';
  el('select-listed').disabled=!selectableLayerKeys().length;
  el('clear-selection').disabled=!selectedKeys.size;el('bulk-delete').disabled=!selectedKeys.size;
  el('copy-names').disabled=!selectedKeys.size;el('rename-selected').disabled=selectedKeys.size!==1;
 }
 function drawLayers(){const host=el('layers');if(!host)return;
  const topBefore=host.scrollTop,active=document.activeElement,focused=host.contains(active)?[...active.attributes].find(a=>['data-pick','data-select-layer','data-eye','data-scroll-expand','data-scroll-edit'].includes(a.name)):null;
  const q=searchText.trim().toLowerCase(),entries=normalized(),{top,assignments}=layerTree(entries);
  const groupMatches=name=>!q||name.toLowerCase().includes(q);
  const itemMatches=e=>!q||`${e.name} ${e.group} ${e.group==='toggle button'?e.item.group||'':''}`.toLowerCase().includes(q);
  const assetRow=(e,nested=false)=>`<div class="scene-layer ${nested?'scene-layer-child':''} ${selectedKeys.has(e.key)?'active':''}" data-scene-row="${esc(e.key)}" draggable="${!q}" title="ドラッグで重なり順を変更"><input type="checkbox" class="scene-layer-check" data-select-layer="${esc(e.key)}" aria-label="${esc(e.name)}を選択" ${selectedKeys.has(e.key)?'checked':''}><button data-pick="${esc(e.key)}" title="${esc(e.name)}${e.group==='toggle button'&&e.item.group?'（排他：'+esc(e.item.group)+'）':''}：選択／ダブルクリック・F2で名前変更" aria-pressed="${selectedKeys.has(e.key)}"><span class="scene-type">${esc(e.group==='toggle button'&&e.item.group?'排他トグル':LABELS[e.group])}</span> ${esc(e.name)}</button><button class="scene-eye" data-eye="${esc(e.key)}" title="編集画面で表示／非表示">${visible.has(e.key)?'非表示':'表示'}</button></div>`;
  const rows=[];
  for(const node of top.slice().reverse()){
   if(node.kind==='asset'){
    if(itemMatches(node.entry))rows.push(assetRow(node.entry));
    continue;
   }
   const name=node.name,children=entries.filter(e=>assignments.get(e.ref)===name),filtered=children.filter(itemMatches);
   if(q&&!groupMatches(name)&&!filtered.length)continue;
   const open=expandedScrollGroups.has(name)||!!q;
   rows.push(`<div class="scene-layer scene-layer-scroll"><button data-scroll-expand="${esc(name)}" aria-expanded="${open}"><span class="scene-group-arrow">${open?'▾':'▸'}</span><span class="scene-type">スクロール</span> ${esc(name)} <span class="scene-group-count">(${children.length})</span></button><button data-scroll-edit="${esc(name)}" title="スクロール範囲を編集">設定</button></div>`);
   if(open)for(const e of filtered.slice().reverse())rows.push(assetRow(e,true));
  }
  host.innerHTML=rows.join('')||'<div class="blank">要素がありません。</div>';host.scrollTop=topBefore;if(focused)[...host.querySelectorAll(`[${focused.name}]`)].find(n=>n.getAttribute(focused.name)===focused.value)?.focus({preventScroll:true});
  host.querySelectorAll('[data-scroll-expand]').forEach(x=>x.onclick=()=>{const name=x.dataset.scrollExpand;expandedScrollGroups.has(name)?expandedScrollGroups.delete(name):expandedScrollGroups.add(name);drawLayers()});
  host.querySelectorAll('[data-scroll-edit]').forEach(x=>x.onclick=()=>attempt(()=>editScrollGroups(x.dataset.scrollEdit)));
  host.querySelectorAll('[data-pick]').forEach(x=>{x.onclick=e=>pickLayer(x.dataset.pick,e);x.ondblclick=()=>{if(selectedKeys.size===1)renameAsset(normalized().find(entry=>entry.key===x.dataset.pick));};});
  host.querySelectorAll('[data-select-layer]').forEach(x=>x.onclick=e=>{if(e.shiftKey)pickLayer(x.dataset.selectLayer,e);else focusSelection(x.dataset.selectLayer,true);});
  updateLayerSelection();
  host.querySelectorAll('[data-eye]').forEach(x=>x.onclick=()=>{visible.has(x.dataset.eye)?visible.delete(x.dataset.eye):visible.add(x.dataset.eye);drawLayers();drawSoon()});
  host.querySelectorAll('[data-scene-row]').forEach(row=>{
   row.addEventListener('contextmenu',event=>{const entry=normalized().find(e=>e.key===row.dataset.sceneRow);if(entry)showSceneContextMenu(event,entry);});
   row.addEventListener('dragstart',event=>{if(searchText.trim()){event.preventDefault();return;}
    layerDragKey=row.dataset.sceneRow;event.dataTransfer.effectAllowed='move';event.dataTransfer.setData('text/plain',layerDragKey);
   });
   row.addEventListener('dragover',event=>{if(layerDragKey){event.preventDefault();event.dataTransfer.dropEffect='move';}});
   row.addEventListener('drop',event=>{event.preventDefault();const from=layerDragKey;layerDragKey=null;attempt(()=>reorderLayer(from,row.dataset.sceneRow));});
   row.addEventListener('dragend',()=>{layerDragKey=null;});
  });
 }
 function drawInspector(){const host=el('inspector'),e=normalized().find(x=>x.key===selected);
  if(!host)return;if(!e){host.innerHTML='<div class="blank">配置された要素を選択してください。</div>';return}
  const multiple=selectedKeys.size>1;
  const r=e.item,ref=e.ref,crit=(state.doc.data.critical||[]).includes(ref),pref=(state.doc.data.prefetch||[]).includes(ref);
  const degrees=(value(e,'rotate')*180/Math.PI);
  const fields=[['px','X',value(e,'px')],['py','Y',value(e,'py')],['sx','倍率X',value(e,'sx',1)],['sy','倍率Y',value(e,'sy',1)],['degrees','回転（度）',degrees],['rotate','回転（rad・保存値）',value(e,'rotate')]];
  host.innerHTML=`<div class="scene-inspector-header"><strong class="scene-copyable">${esc(e.name)}</strong><small>${esc(LABELS[e.group])}</small>${button('名前変更','scene-rename','secondary mini',multiple?'disabled':'')}</div><div class="scene-inspector-actions">${button('名前をコピー','scene-copy-name','ghost mini')}${button('参照名をコピー','scene-copy-ref','ghost mini')}${sourceDetails(e).length?button('素材情報をコピー','scene-copy-source','ghost mini'):''}</div>${multiple?`<p class="muted">${selectedKeys.size}件選択中。詳細設定は最後に選択した要素に適用されます。</p>`:''}`+
   `<div class="scene-inspector-actions">${button(`テキストを編集（${attachedTexts(e).length}件）`,'scene-text-edit','secondary mini',multiple?'disabled':'')}</div>`+
   (e.group==='button'?transitionInspectorMarkup(r.transition):'')+
   (conversionOptions(e).length?`<div class="scene-convert-actions"><h3>種別の変換</h3><div class="scene-inspector-actions">${conversionOptions(e).map(([destination,label])=>`<button type="button" class="btn mini secondary" data-scene-convert="${esc(destination)}">${esc(label)}</button>`).join('')}</div></div>`:'')+
   `<div class="scene-fields">${fields.map(([k,l,v])=>field(id('field-'+k),l,v,'number',(k==='sx'||k==='sy')?'step="0.1" min="0.02" max="32"':'step="any"')).join('')}</div>`+
   `<div class="scene-checks"><label><input type="checkbox" data-check="flip_x" ${r.flip_x?'checked':''}> 左右反転</label><label><input type="checkbox" data-check="flip_y" ${r.flip_y?'checked':''}> 上下反転</label><label><input type="checkbox" data-check="critical" ${crit?'checked':''}> 必須読み込み</label><label><input type="checkbox" data-check="prefetch" ${pref?'checked':''}> 先読み</label></div>`+
   (e.group==='button'?`<h3>ボタンの外観</h3><p class="muted">${Object.hasOwn(r,'repeat_width')?`可変長：${esc(r.repeat_width)}px（横方向）／ 端画像：${esc(['idle','on push'].map(k=>({left:'左端反転',right:'右端反転',both:'左右収録（横並び）',separate:'左右別UV'}[r.state?.[k]?.edge_layout?.mode||'left']||'未対応')).join(' / '))}`:'単一画像・UV'} ／ ${Object.hasOwn(r,'press_scale')?`押下時 ${esc(Number((buttonPressScale(r)*100).toFixed(8)))}%`:'押下時画像切替'}</p>${Object.hasOwn(r,'repeat_width')?'<p class="muted">種別変換は単一画像方式に戻してから行えます。</p>':''}`:'')+
   (e.group==='toggle button'?`<h3>トグルの動作方式</h3><p class="muted">${r.group?'排他：'+esc(r.group):'独立（個別ON/OFF）'}</p><div class="scene-inspector-actions">${button('排他トグル設定','scene-toggle-grouping','secondary mini',selectedEntries().every(item=>item.group==='toggle button')?'':'disabled')}</div><div class="field"><label for="${id('default')}">初期状態</label><select id="${id('default')}">${opt(['off','on'],r.default||'off')}</select></div>`:'')+
   (['animation','button','toggle button'].includes(e.group)?`<div class="field"><label for="scene-animation-se">${e.group==='animation'?'再生開始SE':'操作時SE'}</label><div class="scene-sound-inline"><select id="scene-animation-se">${soundOptions(r.se||'')}</select><button class="btn mini secondary" type="button" id="scene-inspector-se-play" ${r.se?'':'disabled'}>試聴</button><button class="btn mini ghost" type="button" id="scene-inspector-se-manage">SE管理</button></div></div>`:'')+
   (e.group==='window'?`<h3>スライス画像</h3><p class="muted" id="scene-window-display-size">表示サイズ：${windowDimensions(r).join(' × ')} px ／ ${windowSliceModeLabel(r)} ／ ${windowSliceMode(r)==='nine'?'四隅と枠の厚さは原寸':windowSliceMode(r)==='horizontal'?'左右端は原寸幅を維持':'上下端は原寸高さを維持'}</p>${button('分割線・完成プレビュー','scene-window-edit','secondary mini')}<div class="scene-fields"><div class="field"><label>分割方式</label><select id="${id('window-slice-mode')}">${labeledOpt(['nine','horizontal','vertical'],windowSliceMode(r),{nine:'9スライス',horizontal:'左右3スライス',vertical:'上下3スライス'})}</select></div>${[['width','基本幅',r.size?.width??256,'1'],['height','基本高さ',r.size?.height??128,'1'],['left','左分割',r.slice?.left??8,'0'],['right','右分割',r.slice?.right??8,'0'],['top','上分割',r.slice?.top??8,'0'],['bottom','下分割',r.slice?.bottom??8,'0']].map(([k,l,v,min])=>field(id('window-'+k),l,v,'number',`min="${min}" max="8192" step="1"`)).join('')}</div><div class="field"><label>辺・中央の描画</label><select id="${id('window-mode')}">${labeledOpt(['repeat','stretch'],r.fill||'repeat',{repeat:'繰り返し（原寸）',stretch:'伸長'})}</select></div>`:'')+
   (e.group==='image'?`<h3>アイソメトリック座標</h3><div class="scene-checks"><label><input type="checkbox" id="scene-iso-enable" ${r.isometric?'checked':''}> 等角座標を使用</label>${r.isometric?`<label><input type="checkbox" id="scene-iso-snap" ${r.isometric.snap?'checked':''}> 整数座標へ吸着</label>`:''}</div>${r.isometric?`<div class="scene-fields">${Object.entries(r.isometric).filter(([k])=>['x','y','z','tile_width','tile_height'].includes(k)).map(([k,v])=>field(id('iso-'+k),k,v,'number','step="any"')).join('')}</div>`:''}`:'')+
   `<div class="scene-inspector-actions">${e.group!=='animation'?button('素材・UVを編集','scene-source','secondary mini'):''}${['button','toggle button'].includes(e.group)?button('動作とイベント','scene-actions','secondary mini'):''}${e.group==='animation'?button('アニメーション再生','scene-animation','secondary mini'):''}${button('要素をコピー','scene-copy','ghost mini')}${button('貼り付け','scene-paste','ghost mini')}${button('複製','scene-duplicate','secondary mini')}${button('前面へ','scene-front','ghost mini')}${button('背面へ','scene-back','ghost mini')}${button(multiple?`${selectedKeys.size}件を削除`:'削除','scene-delete','danger mini')}</div><div class="scene-inspector-path">${sourceDetails(e).map(([label,text])=>`<div><small>${esc(label)}</small><div class="scene-copyable">${esc(text)}</div></div>`).join('')}</div>`;
  host.querySelector('[data-action=scene-rename]').onclick=()=>renameAsset(e);
  host.querySelector('[data-action=scene-copy-name]').onclick=()=>copySelectionText('name');
  host.querySelector('[data-action=scene-copy-ref]').onclick=()=>copySelectionText('ref');
  const copySourceButton=host.querySelector('[data-action=scene-copy-source]');if(copySourceButton)copySourceButton.onclick=()=>copySources(e);
  fields.forEach(([k])=>{const input=el('field-'+k);
   if(k==='sx'||k==='sy')input.addEventListener('wheel',event=>{
    event.preventDefault();
    const current=Number(input.value);
    if(!Number.isFinite(current))return;
    // One wheel event means exactly 0.1, independent of wheel hardware units.
    const next=Math.round((current+(event.deltaY<0?0.1:-0.1))*10)/10;
    input.value=String(Math.max(0.02,Math.min(32,next)));
    input.dispatchEvent(new Event('change',{bubbles:true}));
   },{passive:false});
   input.onchange=()=>{
   const n=Number(input.value);if(!input.value.trim()||!Number.isFinite(n)||Math.abs(n)>1e6||(k==='sx'||k==='sy')&&(!(n>=.02)||n>32)){notice('有限数を入力してください。倍率は0.02〜32です。',true);refreshTransformFields();return}
   if(e.group==='window'&&(k==='sx'||k==='sy')){const error=windowGeometryError({...r,[k]:n});if(error){notice(error,true);refreshTransformFields();return;}}
   const next={...r};
   if(k==='px'||k==='py'){
    if(!syncIsoFromWorld(next,k==='px'?n:r.px,k==='py'?n:r.py)){
     notice('等角座標の範囲外です。',true);refreshTransformFields();return;
    }
   }else next[k==='degrees'?'rotate':k]=k==='degrees'?n*Math.PI/180:n;
   endNudge();changeDoc(d=>Object.assign(groupData(d,e.group)[e.name],next));refreshTransformFields();updateToolbar();drawSoon();
  }});
  host.querySelectorAll('[data-check]').forEach(x=>x.onchange=()=>attempt(async()=>{
   const key=x.dataset.check;
   if(key!=='critical'&&key!=='prefetch'){
    mutate(d=>{groupData(d,e.group)[e.name][key]=x.checked;},{full:false});return;
   }
   const doc=state.doc,baseline=JSON.stringify(doc.data),enabled=x.checked;
   for(const input of host.querySelectorAll('[data-check="critical"],[data-check="prefetch"]'))input.disabled=true;
   try{
    const flags=await api('/api/scene/edit-root-loading',{
     document:{...sceneEditProjection(doc.data),scene:'draft'},reference:ref,flag:key,enabled
    },{quiet:true});
    if(!x.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)return;
    mutate(d=>{d.critical=flags.critical;d.prefetch=flags.prefetch;},{full:false});
   }finally{
    if(x.isConnected&&state.doc===doc)drawInspector();
   }
  }));
  const grouping=host.querySelector('[data-action=scene-toggle-grouping]');if(grouping)grouping.onclick=()=>attempt(()=>editToggleGrouping());
  if(el('default'))el('default').onchange=x=>attempt(async()=>{
   const input=x.target,next=input.value,doc=state.doc,baseline=JSON.stringify(doc.data);
   input.disabled=true;
   try{
    const changes=await planToggleInitial(doc.data,e.name,next);
    if(!input.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)return;
    if(changes.length)mutate(d=>applyToggleGrouping(d,changes),{full:false});
   }finally{
    if(input.isConnected&&state.doc===doc)drawInspector();
   }
  });
  if(el('animation-se')){
   el('animation-se').onchange=event=>mutate(d=>{const record=groupData(d,e.group)[e.name];if(event.target.value)record.se=event.target.value;else delete record.se;},{full:false});
   el('inspector-se-play').onclick=()=>playSceneSound(r.se,'se',state.doc.data);
   el('inspector-se-manage').onclick=()=>attempt(()=>editSceneAudio('se',r.se));
  }
  if(e.group==='window'){
   host.querySelector('[data-action=scene-window-edit]').onclick=()=>attempt(()=>editWindowSlices(e));
   const source=imageFor({group:'image',item:windowSourceRecord(r)});
   const sliceMode=windowSliceMode(r);
   for(const k of ['left','right','top','bottom'])el('window-'+k).closest('.field').hidden=(sliceMode==='vertical'&&['left','right'].includes(k))||(sliceMode==='horizontal'&&['top','bottom'].includes(k));
   const applyWindowCandidate=candidate=>{const error=windowGeometryError(candidate,source);if(error){notice(error,true);drawInspector();return false;} mutate(d=>{const target=groupData(d,e.group)[e.name];target.size=candidate.size;target.slice=candidate.slice;target.fill=candidate.fill;if(candidate.slice_mode&&candidate.slice_mode!=='nine')target.slice_mode=candidate.slice_mode;else delete target.slice_mode;},{full:false});return true;};
   ['width','height','left','right','top','bottom'].forEach(k=>{el('window-'+k).onchange=x=>{
    const rawInput=x.target.value.trim(),n=Number(rawInput),isSize=['width','height'].includes(k);
    if(!rawInput||!Number.isSafeInteger(n)||n<(isSize?1:0)||n>8192){notice('スライス画像は幅・高さを1〜8192、分割幅を0〜8192の整数で指定してください。',true);drawInspector();return;}
    const loc=isSize?'size':'slice',candidate={...r,size:{...r.size},slice:{...r.slice},fill:r.fill,slice_mode:windowSliceMode(r)};candidate[loc][k]=n;applyWindowCandidate(candidate);
   }});
   el('window-slice-mode').onchange=x=>{const next=x.target.value,candidate={...r,size:{...r.size},slice:{...r.slice},fill:r.fill,slice_mode:next};if(next==='horizontal'){candidate.slice.top=0;candidate.slice.bottom=0;candidate.slice.left=Math.max(1,candidate.slice.left||1);candidate.slice.right=Math.max(1,candidate.slice.right||1);}else if(next==='vertical'){candidate.slice.left=0;candidate.slice.right=0;candidate.slice.top=Math.max(1,candidate.slice.top||1);candidate.slice.bottom=Math.max(1,candidate.slice.bottom||1);}else{candidate.slice.left=Math.max(1,candidate.slice.left||1);candidate.slice.right=Math.max(1,candidate.slice.right||1);candidate.slice.top=Math.max(1,candidate.slice.top||1);candidate.slice.bottom=Math.max(1,candidate.slice.bottom||1);}applyWindowCandidate(candidate);};
   el('window-mode').onchange=x=>applyWindowCandidate({...r,size:{...r.size},slice:{...r.slice},fill:x.target.value,slice_mode:windowSliceMode(r)});
  }
  if(e.group==='image'){
   el('iso-enable').onchange=x=>mutate(d=>{
    const item=groupData(d,e.group)[e.name];
    if(x.target.checked)item.isometric=createIsoAtWorld(item.px,item.py);
    else delete item.isometric;
   },{full:false});
   if(r.isometric){
    el('iso-snap').onchange=x=>mutate(d=>{const item=groupData(d,e.group)[e.name];
     if(x.target.checked){
      if(!updateIsometric(item,{...item.isometric,snap:true},false))throw Error('等角座標の範囲外です。');
     }else item.isometric.snap=false;
    },{full:false});
    Object.keys(r.isometric).filter(k=>el('iso-'+k)).forEach(k=>el('iso-'+k).onchange=x=>{
     const raw=x.target.value.trim(),n=Number(raw);
     const next={};
     if(!raw||!updateIsometric(next,{...r.isometric,[k]:n},false)){
      notice(`等角座標の${k}が範囲外です。`,true);drawInspector();return;
     }
     mutate(d=>Object.assign(groupData(d,e.group)[e.name],next),{full:false});
    });
   }
  }
  host.querySelectorAll('[data-scene-convert]').forEach(button=>button.onclick=()=>attempt(()=>convertAsset(e,button.dataset.sceneConvert)));
  host.querySelector('[data-action=scene-text-edit]').onclick=()=>attempt(()=>editAttachedTexts(e));
  const sourceButton=host.querySelector('[data-action=scene-source]');if(sourceButton)sourceButton.onclick=()=>attempt(openSourceEditor);
  const transitionButton=host.querySelector('[data-action=scene-transition]');if(transitionButton)transitionButton.onclick=()=>attempt(()=>editButtonTransition(e));
  const actions=host.querySelector('[data-action=scene-actions]');if(actions)actions.onclick=()=>attempt(()=>editElementActions(e));
  const animation=host.querySelector('[data-action=scene-animation]');if(animation)animation.onclick=()=>attempt(()=>playSceneAnimation(e));
  host.querySelector('[data-action=scene-copy]').onclick=copyAsset;
  host.querySelector('[data-action=scene-paste]').onclick=pasteAsset;
  host.querySelector('[data-action=scene-duplicate]').onclick=duplicateAsset;
  host.querySelector('[data-action=scene-front]').onclick=()=>attempt(()=>orderMove(1));
  host.querySelector('[data-action=scene-back]').onclick=()=>attempt(()=>orderMove(-1));
  host.querySelector('[data-action=scene-delete]').onclick=deleteAsset;
 }
 function pointerDown(e){
  const canvas=el('edit');if(!canvas)return;
  if(scrollDrag)return;
  if(e.button===1){e.preventDefault();panDrag={id:e.pointerId,x:e.clientX,y:e.clientY,px:pan.x,py:pan.y};canvas.setPointerCapture(e.pointerId);return;}
  if(e.button!==0)return;
  canvas.focus({preventScroll:true});
  // The explicit viewport handle takes precedence; modifiers retain existing asset selection.
  const groupAllowed=scrollMoveEnabled&&!e.shiftKey&&!e.ctrlKey&&!e.metaKey&&!e.altKey;
  const scrollHandleName=groupAllowed?scrollGroupHit(e,true):null;
  if(scrollHandleName!==null){beginScrollDrag(e,scrollHandleName);return;}
  // Handles may extend OUTSIDE the source image, so test them before hit-testing assets.
  const current=normalized().find(x=>x.key===selected);
  let mode=current&&!visible.has(current.key)?handleHit(e,current):null;
  const hit=mode?current:hitTest(e);
  const p=toCanvas(e);
  if(!hit){
   const groupName=groupAllowed?scrollGroupHit(e):null;
   if(groupName!==null){beginScrollDrag(e,groupName);return;}
   if(e.shiftKey){marquee={id:e.pointerId,start:p,end:p,previous:new Set(selectedKeys)};
    canvas.setPointerCapture(e.pointerId);drawSoon();}
   else focusSelection('');
   drag=null;return;
  }
  if(!mode){
   if(e.ctrlKey||e.metaKey){focusSelection(hit.key,true);return;}
   if(!selectedKeys.has(hit.key)||!selectedKeys.size)focusSelection(hit.key);
   else{selected=hit.key;drawInspector();drawLayers();}
  }
  const entry=normalized().find(x=>x.key===selected);
  if(!entry){drag=null;return;}
  const px=value(entry,'px'),py=value(entry,'py'),sx=value(entry,'sx',1),sy=value(entry,'sy',1),rotate=value(entry,'rotate');
  mode=mode||{mode:'move'};
  const centerX=W/2+px,centerY=H/2-py;
  const dx=p.x-centerX,dy=p.y-centerY,co=Math.cos(rotate),si=Math.sin(rotate);
  const origins=mode.mode==='move'?normalized().filter(e=>selectedKeys.has(e.key)).map(e=>({key:e.key,group:e.group,name:e.name,px:value(e,'px'),py:value(e,'py')})):[];
  drag={key:entry.key,id:e.pointerId,start:p,px,py,sx,sy,rotate,origins,mode:mode.mode,corner:mode.corner,
   localStartX:co*dx-si*dy,localStartY:si*dx+co*dy,
   angleStart:Math.atan2(-dy,dx),moved:false};
  canvas.style.cursor=mode.mode==='move'?'move':mode.mode==='rotate'?'crosshair':'nwse-resize';
  canvas.setPointerCapture(e.pointerId);
 }
 function snapPosition(entry,x,y){
  snapGuides=[];
  if(!snap)return {x,y};
  if(snapStep>1){x=Math.round(x/snapStep)*snapStep;y=Math.round(y/snapStep)*snapStep}
  else if(snap){x=Math.round(x);y=Math.round(y)}
  if(!snapAlign&&!snapGap)return {x,y};
  const other=normalized().filter(a=>a.key!==entry.key&&!visible.has(a.key)),image=imageFor(entry);
  const bounds=sourceBounds(entry,image);
  const halfX=(bounds[2]-bounds[0])*Math.abs(drawScale(entry,'sx'))/2,
        halfY=(bounds[3]-bounds[1])*Math.abs(drawScale(entry,'sy'))/2;
  const targets={x:[-W/2,0,W/2],y:[-H/2,0,H/2]};
  const peerCenters={x:[],y:[]};
  for(const a of other){
   const im=imageFor(a),b=sourceBounds(a,im),hX=(b[2]-b[0])*Math.abs(drawScale(a,'sx'))/2,
                         hY=(b[3]-b[1])*Math.abs(drawScale(a,'sy'))/2;
   const xx=value(a,'px'),yy=value(a,'py');
   targets.x.push(xx-hX,xx,xx+hX);targets.y.push(yy-hY,yy,yy+hY);
   peerCenters.x.push(xx);peerCenters.y.push(yy);
  }
  const applyAxis=(axis,pos,half)=>{
   const tolerance=10/Math.max(zoom,.2);let best={distance:tolerance+1,offset:0,value:null};
   if(snapAlign)for(const point of [pos-half,pos,pos+half])for(const target of targets[axis]){
    const diff=target-point;if(Math.abs(diff)<best.distance){best={distance:Math.abs(diff),offset:diff,value:target}}
   }
   if(snapGap&&peerCenters[axis].length>=2){
    const sorted=[...peerCenters[axis]].sort((a,b)=>a-b);
    for(let i=0;i<sorted.length-1;i++){
     const midpoint=(sorted[i]+sorted[i+1])/2,diff=midpoint-pos;
     if(Math.abs(diff)<best.distance)best={distance:Math.abs(diff),offset:diff,value:midpoint};
    }
   }
   if(best.value!==null){snapGuides.push({axis,value:best.value});return pos+best.offset}
   return pos;
  };
  return {x:applyAxis('x',x,halfX),y:applyAxis('y',y,halfY)};
 }
 function pointerMove(e){
  if(scrollDrag){moveScrollDrag(e);return;}
  if(marquee&&marquee.id===e.pointerId){
   marquee.end=toCanvas(e);drawSoon();return;
  }
  if(panDrag&&panDrag.id===e.pointerId){
   const rect=el('edit').getBoundingClientRect();
   pan.x=Math.max(-W,Math.min(W,panDrag.px+(e.clientX-panDrag.x)*W/(rect.width*zoom)));
   pan.y=Math.max(-H,Math.min(H,panDrag.py+(e.clientY-panDrag.y)*H/(rect.height*zoom)));
   drawSoon();return;
  }
  if(!drag){if(!e.buttons)el('edit').style.cursor=scrollGroupHit(e,true)!==null?'grab':'crosshair';return;}
  if(drag.id!==e.pointerId)return;
  const item=normalized().find(x=>x.key===drag.key);if(!item)return;
  const p=toCanvas(e),ctx=drag;
  ctx.moved ||= Math.hypot(p.x-ctx.start.x,p.y-ctx.start.y)>0.6;
  if(ctx.mode==='rotate'){
   const angle=Math.atan2(-(p.y-H/2+ctx.py),p.x-W/2-ctx.px);
   let delta=angle-ctx.angleStart;
   while(delta>Math.PI)delta-=2*Math.PI;
   while(delta< -Math.PI)delta+=2*Math.PI;
   const step=Math.PI/12;
   item.item.rotate=e.shiftKey?Math.round((ctx.rotate+delta)/step)*step:ctx.rotate+delta;
  }else if(ctx.mode==='scale'){
   const dx=p.x-W/2-ctx.px,dy=p.y-H/2+ctx.py,co=Math.cos(ctx.rotate),si=Math.sin(ctx.rotate);
   const localX=co*dx-si*dy,localY=si*dx+co*dy;
   const ratioX=Math.abs(ctx.localStartX)>0.0001?localX/ctx.localStartX:1;
   const ratioY=Math.abs(ctx.localStartY)>0.0001?localY/ctx.localStartY:1;
   let sx=Math.max(0.02,Math.min(32,ctx.sx*ratioX));
   let sy=Math.max(0.02,Math.min(32,ctx.sy*ratioY));
   if(e.shiftKey){const uniform=Math.max(0.02,Math.min(32,Math.min(sx/ctx.sx,sy/ctx.sy)));
    sx=Math.max(0.02,Math.min(32,ctx.sx*uniform));sy=Math.max(0.02,Math.min(32,ctx.sy*uniform));}
   sx=Math.round(sx*1000)/1000;sy=Math.round(sy*1000)/1000;
   if(item.group!=='window'||!windowGeometryError({...item.item,sx,sy})){item.item.sx=sx;item.item.sy=sy;}
  }else{
   const dx=p.wx-ctx.start.wx,dy=p.wy-ctx.start.wy;
   const aligned=snapPosition(item,ctx.px+dx,ctx.py+dy);
   const moveX=aligned.x-ctx.px,moveY=aligned.y-ctx.py;
   for(const origin of ctx.origins){
    const target=normalized().find(e=>e.key===origin.key);
    if(target){target.item.px=origin.px+moveX;target.item.py=origin.py+moveY;}
   }
  }
  drawSoon();const coord=el('cursor');if(coord)coord.textContent=ctx.mode==='rotate'
   ?`回転 ${(value(item,'rotate')*180/Math.PI).toFixed(1)}°`
   :ctx.mode==='scale'?`倍率 X ${value(item,'sx',1).toFixed(2)} / Y ${value(item,'sy',1).toFixed(2)}`
    :`X ${value(item,'px').toFixed(1)} / Y ${value(item,'py').toFixed(1)}`;
 }
 function pointerUp(e){
  if(scrollDrag){if(scrollDrag.id===e.pointerId)void attempt(()=>finishScrollDrag(e));return;}
  if(marquee&&marquee.id===e.pointerId){
   const box=marquee;marquee=null;
   const x0=Math.min(box.start.x,box.end.x),x1=Math.max(box.start.x,box.end.x),
    y0=Math.min(box.start.y,box.end.y),y1=Math.max(box.start.y,box.end.y);
   const picked=readEntries().filter(entry=>{
    if(visible.has(entry.key))return false;
    const poly=entryCorners(entry),xs=poly.map(p=>p[0]),ys=poly.map(p=>p[1]);
    return Math.min(...xs)<=x1&&Math.max(...xs)>=x0&&Math.min(...ys)<=y1&&Math.max(...ys)>=y0;
   });
   selectedKeys=box.previous;
   for(const entry of picked)selectedKeys.add(entry.key);
   selected=picked.at(-1)?.key||[...selectedKeys].at(-1)||'';
   state.sceneSelected=selected;drawLayers();drawInspector();drawSoon();return;
  }
  if(panDrag&&panDrag.id===e.pointerId){panDrag=null;return;}
  if(!drag||drag.id!==e.pointerId)return;
  const ctx=drag;drag=null;el('edit').style.cursor='crosshair';
  const item=normalized().find(x=>x.key===ctx.key);if(!item)return;
  const result={px:value(item,'px'),py:value(item,'py'),sx:value(item,'sx',1),sy:value(item,'sy',1),rotate:value(item,'rotate')};
  // All selected transforms are a single undoable transaction.
  const moved=ctx.mode==='move'&&ctx.origins.length>0;
  const deltas=moved?{x:result.px-ctx.px,y:result.py-ctx.py}:null;
  for(const key of Object.keys(result))item.item[key]=ctx[key];
  if(moved)for(const origin of ctx.origins){
   const target=normalized().find(e=>e.key===origin.key);
   if(target){target.item.px=origin.px;target.item.py=origin.py;}
  }
  if(ctx.moved&&Object.keys(result).some(key=>Math.abs(result[key]-ctx[key])>1e-7)){
   const updates=[];
   if(moved)for(const origin of ctx.origins){
    const raw=groupData(state.doc.data,origin.group)[origin.name];
    const next={isometric:raw.isometric};
    if(!syncIsoFromWorld(next,origin.px+deltas.x,origin.py+deltas.y)){
     notice('等角座標の範囲外です。',true);snapGuides=[];drawSoon();drawInspector();return;
    }
    if(!next.isometric)delete next.isometric;
    updates.push([origin,next]);
   }
   mutate(d=>{
    if(moved)for(const [origin,next] of updates)Object.assign(groupData(d,origin.group)[origin.name],next);
    else Object.assign(groupData(d,item.group)[item.name],result);
   },{full:false});
  }
  snapGuides=[];drawSoon();drawInspector();
 }
 async function selectBackground(){
  modal('背景を設定',`<div class="field"><label>画像</label>${folderSelectorMarkup('scene-background-file')}</div>${sceneImagePreviewMarkup('background')}`,host=>{
   const file=$('#scene-background-file',host).value;if(!file)throw Error('背景画像を選択してください。');mutate(d=>{d.assets.background??={};d.assets.background.main={file:'./'+file}});return true;
  },'設定');
  const host=$('#modal-host');attachSceneImagePreview(host,host.querySelector('#scene-background-file'),host.querySelector('#background-thumb'),host.querySelector('#background-status'));attachFolderSelector(host,'scene-background-file');
 }
 function validateSceneName(name){return validSceneFilename(name)}
 function validateAssetName(name){return /^[\p{L}\p{N}_.-]{1,128}$/u.test(name)}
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
    const names=[...new Set((result.files||[]).map(f=>/^out\/scene\/([^/]+)\.json$/.exec(f.path)?.[1]).filter(validateSceneName))].sort();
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
 function editButtonTransition(e){
  if(e.group!=='button')return;
  const doc=state.doc,original=record(e);if(!original)return;
  modal('シーン遷移：'+e.name,transitionInputMarkup(original.transition),host=>{
   const transition=readTransition(host);
   if(state.doc!==doc||record(e)!==original)throw Error('編集中のボタンが変更されました。選択し直してください。');
   mutate(d=>{const r=groupData(d,'button')[e.name];if(transition)r.transition=transition;else delete r.transition;},{full:false});
   return true;
  },'適用');
  attachTransitionEditor($('#modal-host'),original.transition);
 }
 async function editBackgroundAction(){
  const bg=state.doc.data.assets?.background?.main;
  if(!bg){notice('先に背景画像を設定してください。',true);return;}
  const record=bg.button||{};
  modal('背景ボタンの動作',`<label class="scene-checks"><input id="scene-background-enable" type="checkbox" ${bg.button?'checked':''}> 背景全体をクリック可能にする</label>${actionInputMarkup(record.se,record.transition)}`,host=>{
   const enabled=host.querySelector('#scene-background-enable').checked;
   const action=enabled?readAction(host):null;
   mutate(d=>{const background=d.assets.background.main;if(enabled){background.button={};if(action.se)background.button.se=action.se;if(action.transition)background.button.transition=action.transition}else delete background.button});
   return true;
  },'適用');
  attachTransitionEditor($('#modal-host'),record.transition);
 }
 async function editElementActions(e){
  const record=e.item,group=e.group,scrollNames=Object.keys(scrollGroups());
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const refs=normalized().filter(x=>x.key!==e.key).map(x=>x.ref);
  const originalLayers=drawnEntries(normalized());
  const rawEvents=(record.events||[]),eventNames={hide:'アセット非表示',show:'アセット追加表示（新規素材）',show_existing:'アセット追加表示（既存配置）',show_scroll_group:'グループ表示',hide_scroll_group:'グループ非表示',toggle_scroll_group:'グループ表示切替'};
  let events=clone(rawEvents);
  const transitionMarkup=group==='button'?actionInputMarkup(record.se,record.transition):
    `<div class="field"><label for="scene-action-se">SE（登録名）</label><select id="scene-action-se">${soundOptions(record.se||'')}</select></div><p class="muted">${record.group?'排他トグル：'+esc(record.group):'独立トグル'}（所属の変更は「排他トグル設定」から行います）</p>`;
  const types=group==='button'?['show_scroll_group','hide_scroll_group','toggle_scroll_group']:['hide','show','show_existing','show_scroll_group'];
  const eventDraft=()=>{
   const next=clone(doc.data);groupData(next,group)[e.name].events=clone(events);return next;
  };
  modal('ボタンの動作：'+e.name,transitionMarkup+`<h3>イベント一覧</h3><div id="scene-action-list"></div><div class="field-row"><select id="scene-add-type" aria-label="イベントの種類">${types.map(t=>`<option value="${t}">${eventNames[t]}</option>`).join('')}</select><select id="scene-add-target" aria-label="対象アセットまたはグループ"></select><button type="button" class="btn mini secondary" id="scene-action-add">追加</button></div>${group==='toggle button'?`<p id="scene-existing-event-help" class="muted" hidden>既存配置から選択します。表示可能な登録元トグルのいずれかがONのとき表示され、すべてOFFになると非表示になります。非表示イベントとスクロールの表示制約も適用されます。</p><div id="scene-event-source" hidden>${staticSourceMarkup('scene-event-file','scene-event-asset')}</div>`:''}`,async host=>{
   if(state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中にシーンが変更されました。動作・イベントを開き直してください。');
   const se=host.querySelector('#scene-action-se').value;
   if(se&&!Object.hasOwn(state.doc.data.assets?.se||{},se))throw Error('SEを先に音声素材へ登録してください。');
   const action=group==='button'?readAction(host):{se,transition:null};
   const submitted=JSON.stringify(events),actionInput=host.querySelector('#scene-action-se');
   const current=()=>actionInput.isConnected&&state.doc===doc&&JSON.stringify(doc.data)===baseline&&JSON.stringify(events)===submitted&&actionInput.value===se;
   let next=eventDraft();
   if(group==='toggle button'&&JSON.stringify(rawEvents.filter(event=>event.type==='show'))!==JSON.stringify(events.filter(event=>event.type==='show'))){
    const layers=await api('/api/scene/plan-event-layers',{
     previous:originalLayers.map(entry=>entry.ref),draft:drawnEntries(readEntries(next)).map(entry=>entry.ref)
    },{quiet:true});
    if(!current())return false;
    const removedRefs=new Set(layers.removed),removed=originalLayers.filter(entry=>entry.eventChild&&removedRefs.has(entry.ref));
    if(removed.length||layers.added){
     if(removed.length){next=(await planDeletion(doc.data,removed)).next;if(!current())return false;groupData(next,group)[e.name].events=clone(events);}
     const entries=drawnEntries(readEntries(next)),byRef=new Map(entries.map(entry=>[entry.ref,entry]));
     const ordered=layers.ordered.map(reference=>byRef.get(reference));
     if(ordered.some(entry=>!entry))throw Error('追加表示のレイヤーを確定できませんでした。');
     next.asset_order=ordered.filter(entry=>!entry.eventChild).map(entry=>entry.ref);
     ordered.forEach((entry,index)=>{if(entry.eventChild)entry.eventAsset.layer=index;});
    }
   }
   if(!current())return false;
   const r=groupData(next,group)[e.name];if(action.se)r.se=action.se;else delete r.se;
    if(group==='button'){if(action.transition)r.transition=action.transition;else delete r.transition}
   if(!events.length)delete r.events;
   mutate(d=>Object.assign(d,next));return true;
  },'適用');
  const host=$('#modal-host');if(group==='button')attachTransitionEditor(host,record.transition);
  const list=host.querySelector('#scene-action-list'),type=host.querySelector('#scene-add-type'),target=host.querySelector('#scene-add-target');
  const drawList=()=>{list.innerHTML=events.length?events.map((a,i)=>`<div class="scene-event-row">
   <span>${esc(eventNames[a.type]||a.type)}　${esc(a.target||a.group||a.asset?.name||'')}</span>
   <div class="field-row"><button type="button" class="btn mini ghost" data-event-move="${i},-1" ${i===0?'disabled':''} aria-label="イベントを上へ">↑</button><button type="button" class="btn mini ghost" data-event-move="${i},1" ${i===events.length-1?'disabled':''} aria-label="イベントを下へ">↓</button><button type="button" class="btn mini ghost" data-remove="${i}">削除</button></div></div>`).join(''):'<div class="muted">登録イベントはありません。</div>';
   list.querySelectorAll('[data-remove]').forEach(b=>b.onclick=()=>{events.splice(Number(b.dataset.remove),1);drawList()});
   list.querySelectorAll('[data-event-move]').forEach(b=>b.onclick=()=>{const [ix,delta]=b.dataset.eventMove.split(',').map(Number);const next=ix+delta;
    if(next<0||next>=events.length)return;events.splice(next,0,events.splice(ix,1)[0]);drawList()});};
  const sourceWrap=host.querySelector('#scene-event-source');let readEventSource=null;
  const refreshTargets=()=>{
   const t=type.value;
   target.hidden=t==='show';if(sourceWrap)sourceWrap.hidden=t!=='show';
   const help=host.querySelector('#scene-existing-event-help');if(help)help.hidden=t!=='show_existing';
   if(t==='show'){
    if(!readEventSource){readEventSource=attachStaticSourcePicker(host,'scene-event-file','scene-event-asset');attachFolderSelector(host,'scene-event-file','scene_image');}
    return;
   }
   const options=TARGET_EVENTS.has(t)?refs:scrollNames;
   target.innerHTML=options.map(o=>`<option value="${esc(o)}">${esc(o)}</option>`).join('');
  };
  type.onchange=()=>{void refreshTargets()};
  const addEvent=host.querySelector('#scene-action-add');
  addEvent.onclick=()=>attempt(async()=>{
   if(addEvent.disabled)return;addEvent.disabled=true;
   try{const t=type.value,to=target.value;
   if(t==='show'){
    const source=await readEventSource();
    if(!addEvent.isConnected||type.value!==t||state.doc!==doc||JSON.stringify(doc.data)!==baseline)return;
    const submitted=JSON.stringify(events);
    const event=await api('/api/scene/plan-show-image',{references:drawnEntries(readEntries(eventDraft())).map(entry=>entry.ref),
     previous:originalLayers.map(entry=>entry.ref),event_count:events.length,source},{quiet:true});
    if(!addEvent.isConnected||type.value!==t||state.doc!==doc||JSON.stringify(doc.data)!==baseline||JSON.stringify(events)!==submitted)return;
    events.push(event);
   }else{
    const submitted=JSON.stringify(events);
    const event=await api('/api/scene/plan-reference-event',{roots:normalized().map(entry=>entry.ref),owner:e.ref,
     groups:scrollGroups(),events,type:t,target:to},{quiet:true});
    if(!addEvent.isConnected||type.value!==t||target.value!==to||state.doc!==doc||JSON.stringify(doc.data)!==baseline||JSON.stringify(events)!==submitted)return;
    events.push(event);
   }
   drawList();
   }finally{addEvent.disabled=false;}
  });
  void refreshTargets();drawList();
 }
 async function rewriteScrollEventReferences(doc,oldName,newName){
  if(!oldName||oldName===newName)return;
  const records=[],events=[];
  const visit=(record,depth)=>{
   if(!record||depth>8||!Array.isArray(record.events))return;
   records.push(record);
   for(const event of record.events){
    if(event?.group===oldName)events.push(event);
    if(event?.type==='show'&&event.asset?.data)visit(event.asset.data,depth+1);
   }
  };
  for(const kind of ['button','toggle button'])for(const entry of Object.values(doc.assets?.ui?.[kind]||{}))visit(entry,0);
  if(!events.length)return;
  const fields=events.map(({type,group})=>({type,group}));
  const changed=await api('/api/scene/scroll-event-plan',{previous:oldName,replacement:newName,events:fields},{quiet:true});
  const targets=new Set(changed.map(index=>events[index]));
  if(newName){for(const event of targets)event.group=newName;}
  else for(const record of records)record.events=record.events.filter(event=>!targets.has(event));
 }
 async function planScrollGroupEdit(doc,previous,replacement,settings){
  if(doc.version===2){
   const updated=await api('/api/scene/edit-scroll-group',{document:doc,previous,replacement,settings},{quiet:true});
   if(updated)return preserveSceneRegistryOrder(doc,updated,{kind:'scroll_groups',previous,replacement});
  }
  const next=clone(doc);
  const groups=next.scroll_groups??={};
  if(previous!==null&&previous!==replacement){
   await rewriteScrollEventReferences(next,previous,replacement);
   delete groups[previous];
  }
  if(replacement!==null)Object.defineProperty(groups,replacement,{
   value:settings,enumerable:true,configurable:true,writable:true
  });
  return next;
 }
 async function editScrollGroups(initialName=''){
  const doc=state.doc,baseline=JSON.stringify(doc.data);
  const groups=scrollGroups(),names=Object.keys(groups),entries=drawnEntries(normalized());
  const selectedName=names.includes(initialName)?initialName:(names[0]||'');
  modal('スクロール範囲',`<div class="field-row"><div class="field"><label>既存グループ</label><select id="group-select"><option value="">新規作成</option>${names.map(n=>`<option value="${esc(n)}">${esc(n)}</option>`).join('')}</select></div>${button('削除','group-remove','danger mini')}</div>
    ${field('group-name','グループ名','scroll_1')}<div class="scene-fields">${[['px','中心X',0],['py','中心Y',0],['width','幅',640],['height','高さ',360]].map(([k,l,v])=>field('group-'+k,l,v,'number','step="any"')).join('')}</div>
    <div class="scene-checks"><label><input id="group-x" type="checkbox"> 横スクロール</label><label><input id="group-y" type="checkbox" checked> 縦スクロール</label></div><h3>表示範囲に含める要素</h3><div class="scene-group-members">${entries.map(e=>`<label><input data-member="${esc(e.ref)}" type="checkbox"> ${esc(e.name)} (${esc(LABELS[e.group])}${e.eventChild?'・追加表示':''})</label>`).join('')}</div>`,async host=>{
   const original=host.querySelector('#group-select').value,name=host.querySelector('#group-name').value.trim();
   if(!validateAssetName(name)||name!==original&&groups[name])throw Error('グループ名が重複しているか不正です。');
   const values={};for(const k of ['px','py','width','height']){
    const n=Number(host.querySelector('#group-'+k).value);if(!Number.isFinite(n))throw Error('座標・寸法には有限数が必要です。');values[k]=n;
   }
   if(Math.abs(values.px)>POSITION_LIMIT||Math.abs(values.py)>POSITION_LIMIT)throw Error(`中心座標は±${POSITION_LIMIT}の範囲で指定してください。`);
   values.scroll_x=host.querySelector('#group-x').checked;values.scroll_y=host.querySelector('#group-y').checked;
   if(!scrollGeometry(values))throw Error('幅は1〜7680、高さは1〜4320で指定してください。');
   values.members=[...host.querySelectorAll('[data-member]:checked')].map(x=>x.dataset.member);
   const renamed=Boolean(original&&name!==original),dialogSelect=host.querySelector('#group-select');
   const next=await planScrollGroupEdit(doc.data,original||null,name,values);
   if(!dialogSelect.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中のシーンが変更されました。設定を開き直してください。');
   mutate(d=>{d.assets=next.assets;d.scroll_groups=next.scroll_groups;});
   if(renamed){
    if(expandedScrollGroups.delete(original))expandedScrollGroups.add(name);
    if(groupVisibility.has(original)){groupVisibility.set(name,groupVisibility.get(original));groupVisibility.delete(original)}
    if(groupOffsets.has(original)){groupOffsets.set(name,groupOffsets.get(original));groupOffsets.delete(original)}
   }
   return true;
  },'保存');
  const host=$('#modal-host'),select=host.querySelector('#group-select');
  const sync=()=>{const name=select.value,g=groups[name]||{};host.querySelector('#group-name').value=name||'scroll_'+(names.length+1);
   for(const k of ['px','py','width','height'])host.querySelector('#group-'+k).value=g[k]??({px:0,py:0,width:640,height:360}[k]);
   host.querySelector('#group-x').checked=!!g.scroll_x;host.querySelector('#group-y').checked=g.scroll_y??true;
   host.querySelectorAll('[data-member]').forEach(node=>node.checked=(g.members||[]).includes(node.dataset.member));};
  select.onchange=sync;select.value=selectedName;sync();
  const remove=host.querySelector('[data-action=group-remove]');
  remove.onclick=()=>attempt(async()=>{if(!select.value||remove.disabled)return;const name=select.value;
   let next;
   remove.disabled=true;
   try{next=await planScrollGroupEdit(doc.data,name,null,null);}finally{remove.disabled=false;}
   if(!select.isConnected||state.doc!==doc||JSON.stringify(doc.data)!==baseline)throw Error('編集中のシーンが変更されました。設定を開き直してください。');
   mutate(d=>{d.assets=next.assets;if(Object.keys(next.scroll_groups).length)d.scroll_groups=next.scroll_groups;else delete d.scroll_groups;});
   groupVisibility.delete(name);groupOffsets.delete(name);expandedScrollGroups.delete(name);
   closeDialog();});
 }
 function renameSceneAudio(d,type,oldName,newName){
  if(!['se','bgm'].includes(type)||!Object.hasOwn(d.assets?.[type]||{},oldName))throw Error('音声が見つかりません。');
  if(!validateAssetName(newName))throw Error('音声名の形式を確認してください。');
  if(newName===oldName)return false;
  if(Object.hasOwn(d.assets[type],newName))throw Error('同名の音声が登録されています。');
  d.assets[type]=Object.fromEntries(Object.entries(d.assets[type]).map(([key,value])=>[key===oldName?newName:key,value]));
  const before=type+'.'+oldName,after=type+'.'+newName;
  for(const key of ['critical','prefetch','asset_order'])if(Array.isArray(d[key]))d[key]=d[key].map(ref=>ref===before?after:ref);
  if(type==='se'){
   const replaceReferences=record=>{
    if(!record||typeof record!=='object')return;
    if(!Array.isArray(record)&&Object.hasOwn(record,'se')&&record.se===oldName)record.se=newName;
    for(const child of Object.values(record))if(child&&typeof child==='object')replaceReferences(child);
   };
   replaceReferences(d.assets?.ui);replaceReferences(d.assets?.animation);replaceReferences(d.assets?.background);
  }
  return true;
 }
 function removeSceneAudio(d,type,name){
  delete d.assets[type][name];
  const ref=type+'.'+name;
  for(const key of ['critical','prefetch','asset_order'])if(Array.isArray(d[key]))d[key]=d[key].filter(v=>v!==ref);
  if(type==='se'){
   const clear=record=>{
    if(!record||typeof record!=='object')return;
    if(!Array.isArray(record)&&Object.hasOwn(record,'se')&&record.se===name)delete record.se;
    for(const child of Object.values(record))if(child&&typeof child==='object')clear(child);
   };
   clear(d.assets?.ui);clear(d.assets?.animation);clear(d.assets?.background);
  }
 }
 async function editSceneAudioRegistration(doc,type,name,destination){
  const next=clone(doc);
  if(next.version===2){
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
   <div class="scene-audio-player"><audio id="scene-audio-player" controls preload="none" aria-label="音声試聴プレーヤー"></audio><button class="btn mini ghost" type="button" id="scene-audio-stop">停止</button><label class="scene-hca-consent"><input id="scene-hca-allow" type="checkbox" ${allowHcaDecoder?'checked':''}> HCA試聴を許可（外部デコーダー）</label><span id="scene-audio-status" role="status">試聴する音源を選択してください。</span></div>`,null,'閉じる');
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
  const filteredFiles=()=>{const terms=sourceFilter.value.trim().toLowerCase().split(/\s+/).filter(Boolean);return files.filter(file=>terms.every(term=>file.path.toLowerCase().includes(term)));};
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
   const generation=++scan;audioCache.clear();loading=true;get('scene-audio-refresh').disabled=true;drawFiles();
   try{
    const result=await api('/api/files?kind=audio',undefined,{quiet:true});
    if(!active()||generation!==scan)return;
    files=result.files.filter(f=>typeof f.path==='string'&&f.path.startsWith(ROOT)&&/\.(wav|mp3|ogg|hca)$/i.test(f.path));fileSet=new Set(files.map(f=>f.path));scanReady=true;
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
    player.src=uri;player.loop=type==='bgm';player.volume=audioVolume[type];player.load();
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
   if(event.target.checked&&!allowHcaDecoder&&!confirm('アプリ直下のvgmstream-win64/vgmstream-cli.exeを使うHCA変換を許可しますか？')){event.target.checked=false;return;}
   allowHcaDecoder=event.target.checked;audioCache.clear();stopTrial();stopSceneAudio();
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
   stopTrial();stopSceneAudio(type);audioCache.clear();
   const edited=preserveSceneRegistryOrder(doc.data,plan,{kind,previous:oldName,replacement:name});
   mutate(d=>{
    for(const key of ['assets','asset_order','critical','prefetch'])d[key]=edited[key];
    if(Object.hasOwn(d,'scroll_groups'))d.scroll_groups=edited.scroll_groups;
   },{full:false});
   if(type==='bgm'&&previewBgmName===oldName)previewBgmName=name;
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
 async function playSceneAnimation(e){
  const info=await api('/api/scene/animation-info',{entry:e.item});
  const movements=info.movements||[],move=movements.find(x=>x.name===e.item.key)||movements[0];
  if(!move)throw Error('素材にアニメーションがありません。');
  modal('アニメーション：'+e.name,`<div class="field"><label>Motion</label><select id="scene-action-motion">${opt(movements.map(m=>m.name),move.name)}</select></div>
   <div class="field-row"><button id="scene-anim-play" class="btn secondary mini">再生／停止</button><input id="scene-anim-frame" type="number" min="0" max="${move.duration-1}" value="0"><span id="scene-anim-status">0 / ${move.duration-1}f</span></div>
   <div class="field"><input type="range" id="scene-anim-range" min="0" max="${move.duration-1}" value="0"></div>`,host=>{
    const key=host.querySelector('#scene-action-motion').value;
    mutate(d=>groupData(d,e.group)[e.name].key=key,{full:false});
    animationFrame=0;if(animationTimer){clearInterval(animationTimer);animationTimer=null}return true;
  },'Motionを設定');
  const host=$('#modal-host'),motionSel=host.querySelector('#scene-action-motion'),range=host.querySelector('#scene-anim-range'),frame=host.querySelector('#scene-anim-frame'),status=host.querySelector('#scene-anim-status');
  let running=false,current=move;
  const sync=()=>{range.max=frame.max=current.duration-1;const v=Math.max(0,Math.min(current.duration-1,Number(range.value)||0));
   range.value=frame.value=v;status.textContent=v+' / '+(current.duration-1)+'f';animationFrame=v;drawSoon();};
  const stop=()=>{running=false;if(animationTimer)clearInterval(animationTimer);animationTimer=null;};
  motionSel.onchange=()=>{stop();current=movements.find(x=>x.name===motionSel.value);range.value='0';sync();};
  range.oninput=sync;frame.onchange=()=>{range.value=frame.value;sync()};
  host.querySelector('#scene-anim-play').onclick=()=>{if(running){stop();return}
   running=true;animationTimer=setInterval(()=>{if(!host.isConnected){stop();return}
    const next=clock().next_clip_index(Number(range.value),current.duration,Number(Boolean(current.loop)));
    if(Number.isNaN(next)){stop();return}
    range.value=next;sync();},1000/current.fps)};
  sync();
 }
 function render(){if(!state.doc)return;cancelScrollDrag();endNudge();const active=document.activeElement,sameDoc=renderedDoc===state.doc,restoreCanvas=sameDoc&&active===el('edit'),restoreLayer=sameDoc&&!!active?.closest('#scene-layers [data-pick]'),layerTop=sameDoc?(el('layers')?.scrollTop||0):0,inspectorTop=sameDoc?(el('inspector')?.scrollTop||0):0;renderedDoc=state.doc;clearPreviewPress();pruneSceneAudio();closeSceneContextMenu();version++;
  const host=$('#editor');if(!host)return;
  host.classList.add('scene-editor-host');host.innerHTML=`<div class="scene-shell">
    <div class="scene-toolbar"><label>シーン名 <input id="scene-name" value="${esc(state.doc.data.scene||'')}" aria-label="シーン名"></label><small id="scene-filename" class="muted">保存先: ${esc(sceneFilePath(state.doc.data.scene||''))}</small>
    <span id="scene-save-status" class="${state.dirty?'badge warn':'badge ok'}">${state.dirty?'未保存':'保存済み'}</span>
    <button id="scene-draft-review" type="button" class="btn mini secondary" hidden>下書きあり・差分確認</button>
    ${button('元に戻す','doc-undo','ghost mini')}${button('やり直す','doc-redo','ghost mini')}${button('保存','doc-save','mini',state.dirty?'':'disabled')}${button('検証','doc-validate','ghost mini')}${button('JSON','doc-json','ghost mini')}<button id="scene-diagnostic" class="btn ghost mini" type="button">診断の詳細</button>
    ${button('素材プレビュー','scene-library','ghost mini')}${button('背景設定','scene-bg','ghost mini')}${button('背景削除','scene-bg-clear','ghost mini')}${button('スクロール範囲','scene-scroll','ghost mini')}${button('BGM / SE 管理','scene-audio','secondary mini')}${button('背景ボタン','scene-background-action','ghost mini')}
    </div><div class="scene-workspace">
     <div class="scene-work-left"><div class="scene-pane-bar"><strong>編集画面</strong><label title="プレビューで現在表示される要素だけを編集画面にも表示します。保存データは変更しません。"><input type="checkbox" id="scene-sync-preview">プレビュー表示を同期</label><label title="ONのときだけスクロール枠をドラッグできます。OFFでも枠とプレビューは表示されます。"><input type="checkbox" id="scene-scroll-move">スクロール枠を移動</label><span class="scene-canvas-hint" title="等角座標の整数吸着時はタイル単位で移動。回転はShiftで15°刻み。">右クリック：追加 ／ 矢印：1px（Shift：10px） ／ 角：拡縮 ／ 丸：回転</span><label><input type="checkbox" id="scene-grid"> 方眼</label><label><input type="checkbox" id="scene-snap" checked> グリッド</label><select id="scene-snap-size" aria-label="グリッド間隔"><option value="1">1px</option><option value="5">5px</option><option value="10">10px</option></select><label><input type="checkbox" id="scene-snap-align" checked>端・中心</label><label><input type="checkbox" id="scene-snap-gap" checked>等間隔</label><button class="btn mini ghost" id="scene-zoom-out">−</button><span id="scene-zoom-label">100%</span><button class="btn mini ghost" id="scene-zoom-in">＋</button><button class="btn mini ghost" id="scene-fit">全体</button></div>
      <div class="scene-canvas-wrap"><canvas width="${W}" height="${H}" id="scene-edit" aria-label="編集キャンバス。矢印で移動、Shift+矢印で大きく移動。右クリックで要素を追加。スクロール枠を移動にチェックすると移動ラベルをドラッグして位置変更" tabindex="0"></canvas></div><div class="scene-status"><span id="scene-coordinates"></span><span id="scene-cursor"></span></div>
      <div class="scene-pane-bar scene-layer-bar"><strong>配置要素</strong><select id="scene-new-group">${groups.map(g=>`<option value="${esc(g)}">${esc(LABELS[g])}</option>`).join('')}</select>${button('追加','scene-add','secondary mini')}<input id="scene-search" placeholder="名前で絞り込む" value="${esc(searchText)}" aria-label="要素名検索"></div>
      <div class="scene-pane-bar scene-selection-bar"><span id="scene-selection-count" aria-live="polite"></span><button id="scene-select-listed" class="btn ghost mini" type="button">全要素を選択</button><button id="scene-clear-selection" class="btn ghost mini" type="button">選択解除</button><button id="scene-rename-selected" class="btn secondary mini" type="button">名前変更</button><button id="scene-copy-names" class="btn ghost mini" type="button">名前をコピー</button><button id="scene-bulk-delete" class="btn danger mini" type="button">選択を削除</button></div><div id="scene-layers" class="scene-layers"></div></div>
     <div class="scene-work-right"><div class="scene-pane-bar"><strong>プレビュー</strong><button class="btn ghost mini" id="scene-preview-apply" title="現在のプレビュー表示状態を編集画面の表示フィルターに反映します">表示状態を編集側へ反映</button><span class="scene-render-status" id="scene-render-status" role="status" aria-live="polite"></span><button class="btn ghost mini" id="scene-preview-animation-toggle" type="button">アニメ停止</button><label><input id="scene-preview-interact" type="checkbox" checked> ボタン操作</label></div>
       <div class="scene-preview-audio"><label for="scene-preview-bgm">BGM</label><select id="scene-preview-bgm" aria-label="試聴するBGM"></select><button class="btn mini secondary" id="scene-bgm-play" type="button">再生</button><button class="btn mini ghost" id="scene-bgm-stop" type="button">停止</button><span id="scene-bgm-status" class="muted" role="status"></span><label for="scene-bgm-volume">BGM音量 <output id="scene-bgm-volume-value">${Math.round(audioVolume.bgm*100)}%</output></label><input id="scene-bgm-volume" type="range" min="0" max="100" value="${Math.round(audioVolume.bgm*100)}"><label for="scene-se-volume">SE音量 <output id="scene-se-volume-value">${Math.round(audioVolume.se*100)}%</output></label><input id="scene-se-volume" type="range" min="0" max="100" value="${Math.round(audioVolume.se*100)}"></div>
       <div class="scene-pane-bar"><label for="scene-preview-condition">試験用の遷移条件</label><input id="scene-preview-condition" type="text" maxlength="128" autocomplete="off" spellcheck="false"><button id="scene-preview-back" class="btn ghost mini" type="button" ${previewDocument?'':'disabled'}>編集中のシーンに戻る</button></div>
       <div class="scene-canvas-wrap scene-preview-wrap"><canvas width="${W}" height="${H}" id="scene-preview" aria-label="シーンプレビュー" tabindex="0"></canvas></div>
       <div class="scene-pane-bar"><strong>選択要素の設定</strong></div><div id="scene-inspector" class="scene-inspector"></div>
     </div></div><div class="scene-message" id="scene-message"></div></div>`;
  wireDocToolbar();
  el('preview-back').onclick=returnToEditedPreview;
  el('preview-apply').disabled=Boolean(previewDocument);
  el('draft-review').onclick=showSceneDraftReview;
  el('diagnostic').onclick=()=>{
   const findings=previewDocument?previewFindings:state.doc?.findings||[];
   const errors=[...imageCache.entries(),...textRasterCache.entries()].filter(([,item])=>item.status==='error');
   const intro=previewDocument?`プレビュー中のシーン：${previewDocument.scene}`:
    '最後の検証結果と現在の画像・テキストキャッシュのエラーを表示します。最新の検証は「検証」から実行できます。';
   modal('シーンの診断',`<p class="muted">${esc(intro)}</p>${findingsHTML(findings)}${errors.length?`<div class="panel"><h3>画像・テキストエラー（${errors.length}件）</h3><div class="validation-findings">${errors.map(([key,item])=>`<p>${esc(item.reason)}<br><code>${esc(key)}</code></p>`).join('')}</div></div>`:''}${!findings.length&&!errors.length?'<p>記録された診断はありません。</p>':''}`,null,'閉じる');
  };
  $('#scene-name').onchange=e=>{const value=e.target.value.trim();if(!validSceneFilename(value)){notice(`シーン名は${SCENE_NAME_FORMAT}で指定してください。`,true);e.target.value=state.doc.data.scene;return}mutate(d=>d.scene=value,{full:false})};
  el('scroll-move').checked=scrollMoveEnabled;el('scroll-move').onchange=e=>{scrollMoveEnabled=e.target.checked;cancelScrollDrag();el('edit').style.cursor='crosshair';drawSoon();};
  el('sync-preview').checked=editorPreviewSync;el('sync-preview').onchange=e=>{editorPreviewSync=e.target.checked;drawSoon()};
  el('preview-apply').onclick=()=>{const shown=previewSnapshot().visibleKeys;visible=new Set(normalized().filter(e=>!shown.has(e.key)).map(e=>e.key));editorPreviewSync=false;el('sync-preview').checked=false;drawLayers();drawSoon();notice('プレビューの表示状態を編集画面に反映しました（JSONは変更されません）。')};
  el('grid').checked=showGrid;el('snap').checked=snap;el('snap-align').checked=snapAlign;el('snap-gap').checked=snapGap;el('snap-size').value=String(snapStep);
  el('grid').onchange=e=>{showGrid=e.target.checked;drawSoon()};el('snap').onchange=e=>snap=e.target.checked;el('snap-align').onchange=e=>snapAlign=e.target.checked;el('snap-gap').onchange=e=>snapGap=e.target.checked;el('snap-size').onchange=e=>snapStep=Number(e.target.value);
  el('zoom-out').onclick=()=>{zoom=Math.max(.25,zoom/1.25);el('zoom-label').textContent=Math.round(zoom*100)+'%';drawSoon()};
  el('zoom-in').onclick=()=>{zoom=Math.min(4,zoom*1.25);el('zoom-label').textContent=Math.round(zoom*100)+'%';drawSoon()};
  el('fit').onclick=()=>{zoom=1;pan={x:0,y:0};el('zoom-label').textContent='100%';drawSoon()};
  el('edit').addEventListener('contextmenu',showSceneContextMenu);
  el('edit').addEventListener('pointerdown',pointerDown);
  el('edit').addEventListener('pointermove',pointerMove);
  el('edit').addEventListener('pointerup',pointerUp);
  el('edit').addEventListener('lostpointercapture',e=>{if(scrollDrag?.id===e.pointerId)cancelScrollDrag();});
  el('edit').addEventListener('pointercancel',e=>{
   if(scrollDrag){if(scrollDrag.id===e.pointerId)cancelScrollDrag();return;}
   marquee=null;
   if(drag){const item=normalized().find(x=>x.key===drag.key);if(item)for(const key of ['px','py','sx','sy','rotate'])item.item[key]=drag[key];
    for(const origin of drag.origins||[]){const target=normalized().find(x=>x.key===origin.key);if(target){target.item.px=origin.px;target.item.py=origin.py;}}
   }drag=null;panDrag=null;drawSoon();
  });
  el('edit').addEventListener('wheel',e=>{if(e.ctrlKey){e.preventDefault();zoom=Math.max(.25,Math.min(4,zoom*(e.deltaY>0?0.9:1.1)));el('zoom-label').textContent=Math.round(zoom*100)+'%';drawSoon()}},{passive:false});
  el('preview-animation-toggle').onclick=()=>{previewAnimationPlaying=!previewAnimationPlaying;el('preview-animation-toggle').textContent=previewAnimationPlaying?'アニメ停止':'アニメ再生';if(previewAnimationPlaying)clock().preview_seek(performance.now(),animationFrame);};
  // Scroll groups are wheel-controlled viewports. Pointer drag is reserved for
  // clicking buttons/toggles and must never pan the contents of a group.
  el('preview').addEventListener('pointerdown',e=>{
   if(e.button!==0||previewPress)return;
   el('preview').focus({preventScroll:true});
   if(!el('preview-interact').checked)return;
   const hit=previewHit(e);
   const allowBackground=Boolean(previewData().assets?.background?.main?.button);
   const core=clock();
   writePreviewLayoutInput(core,JSON.stringify([hit?.key??'',hit?.ref??'']));
   if(!core.preview_input_press(e.pointerId,e.button,0,version,Number(allowBackground)))return;
   previewPress={id:e.pointerId,group:hit?.group};
   try{el('preview').setPointerCapture(e.pointerId);}
   catch(error){
    clearPreviewPress();drawSoon();
    if(error.name!=='NotFoundError')notice(error.message,true);
    return;
   }
   drawSoon();
  });
  // A normal button's press is irrevocably cancelled on exit from its
  // unscaled hit area, even if the same pointer later re-enters it.
  el('preview').addEventListener('pointermove',e=>{
   const press=previewPress;if(!press||press.id!==e.pointerId||press.group!=='button')return;
   const hit=el('preview-interact').checked?previewHit(e,true):null,core=clock();
   writePreviewLayoutInput(core,hit?.key??'');
   if(core.preview_input_move(e.pointerId,version)){clearPreviewPress();drawSoon();}
  });
  el('preview-interact').addEventListener('change',()=>{
   if(!el('preview-interact').checked&&previewPress){clearPreviewPress();drawSoon();}
  });
  const previewRelease=e=>{
   const press=previewPress;
   if(!press||press.id!==e.pointerId)return;
   const enabled=el('preview-interact').checked;
   const hit=enabled?previewHit(e,press.group==='button'):null;
   const core=clock();
   writePreviewLayoutInput(core,hit?.key??'');
   const activate=core.preview_input_release(e.pointerId,version,Number(!enabled));
   clearPreviewPress();drawSoon();
   if(!activate)return;
   if(!hit){
    const button=previewData().assets?.background?.main?.button;
    if(button)void applyInteraction({group:'background',item:button},true);
    return;
   }
   if(hit.group==='toggle button')switchPreviewToggle(hit);
   else if(hit.group==='button')applyInteraction(hit,true);
   else if(hit.group==='animation'){
    if(pausedAnimations.has(hit.key)){
     pausedAnimations.delete(hit.key);animationEpoch.set(hit.key,animationFrame);
     playAttachedEffect(hit.item);
    }else pausedAnimations.add(hit.key);
    drawSoon();
   }else if(hit.group==='background')playAttachedEffect(hit.item);
  };
  el('preview').addEventListener('pointerup',previewRelease);
  const cancelPreviewPress=e=>{if(previewPress&&previewPress.id!==e.pointerId)return;clearPreviewPress();drawSoon();};
  el('preview').addEventListener('pointercancel',cancelPreviewPress);
  el('preview').addEventListener('lostpointercapture',cancelPreviewPress);
  el('preview').addEventListener('wheel',e=>{
   const group=previewScrollGroupAt(e);
   if(!group)return;
   // Own the wheel event inside the group even at the scroll limit, so that
   // the outer page never scrolls instead of the viewport.
   e.preventDefault();
   const g=previewScrollGroups()[group];
   const core=clock(),axes=Number(Boolean(g.scroll_x))+2*Number(Boolean(g.scroll_y));
   if(!core.scroll_wheel(e.deltaX,e.deltaY,e.deltaMode,Number(e.shiftKey),axes))return;
   if(previewPress?.group==='button'){
    clearPreviewPress();drawSoon();
   }
   applyScroll(group);
  },{passive:false});
  el('search').oninput=e=>{searchText=e.target.value;layerSelectionAnchor=null;drawLayers()};
  el('select-listed').onclick=selectListed;el('clear-selection').onclick=clearSelection;el('rename-selected').onclick=()=>renameAsset();el('copy-names').onclick=()=>copySelectionText('name');el('bulk-delete').onclick=deleteAsset;
  host.querySelector('[data-action=scene-add]').onclick=()=>createAsset();
  host.querySelector('[data-action=scene-library]').onclick=()=>attempt(openSceneAssetBrowser);
  host.querySelector('[data-action=scene-bg]').onclick=()=>attempt(selectBackground);
  host.querySelector('[data-action=scene-bg-clear]').onclick=()=>mutate(d=>{d.assets.background??={};delete d.assets.background.main});
  host.querySelector('[data-action=scene-scroll]').onclick=()=>attempt(editScrollGroups);
  host.querySelector('[data-action=scene-audio]').onclick=()=>attempt(editSceneAudio);
  host.querySelector('[data-action=scene-background-action]').onclick=()=>attempt(editBackgroundAction);
  el('preview-bgm').onchange=event=>{previewBgmName=event.target.value;updateAudioControls();};
  el('bgm-play').onclick=()=>playSelectedPreviewBgm();
  el('bgm-stop').onclick=()=>stopSceneAudio('bgm');
  for(const kind of ['bgm','se'])el(kind+'-volume').oninput=event=>{updateAudioVolume(kind,Number(event.target.value));el(kind+'-volume-value').textContent=event.target.value+'%';};
  updateAudioControls();updateToolbar();drawLayers();drawInspector();drawSoon();if(previewAnimationTimer===null)beginSceneAnimation();
  el('layers').scrollTop=layerTop;el('inspector').scrollTop=inspectorTop;el('zoom-label').textContent=Math.round(zoom*100)+'%';
  if(restoreCanvas||restoreLayer){const row=restoreLayer?[...el('layers').querySelectorAll('[data-pick]')].find(b=>b.dataset.pick===selected):null;(row||el('edit')).focus({preventScroll:true});}
  const finding=state.doc.findings||[];const significant=finding.filter(x=>x.severity==='error');
  if(significant.length)el('message').textContent='検証エラー: '+significant.slice(0,2).map(x=>x.message).join(' / ');
 }
 function reset(){previewDocument=null;previewLayers=[];previewFindings=[];previewClock?.preview_route_cancel();textEditorView=null;for(const job of textRasterQueue){job.status='cancelled';job.complete(job);}textRasterQueue=[];textRasterCache.clear();cancelScrollDrag();scrollMoveEnabled=false;endNudge();layerSelectionAnchor=null;selectionInitialized=false;renderedDoc=null;previewBgmName='';searchText='';closeSceneContextMenu();audioCache.clear();allowHcaDecoder=false;stopSceneAnimation();stopSceneAudio();animationInfo.clear();animationSheets.clear();lastAnimationImage.clear();previewAnimationPlaying=true;snapGuides=[];if(animationTimer){clearInterval(animationTimer);animationTimer=null;}animationFrame=0;groupVisibility.clear();groupOffsets.clear();expandedScrollGroups.clear();editorPreviewSync=false;visible.clear();toggleStates.clear();togglePreviewConfig.clear();clearPreviewPress();selected='';selectedKeys.clear();marquee=null;drag=null;panDrag=null;assetClipboard=null;pasteCount=0;layerDragKey=null;pausedAnimations.clear();animationEpoch.clear();zoom=1;pan={x:0,y:0};version++;imageCache.clear();}
 return {render,reset,readEntries,keyboard,scrollLimits,updateDraftStatus,updateToolbar,validSceneName,refreshFindings:()=>drawSoon(),selection:()=>[...selectedKeys],previewOrder:()=>previewSnapshot().entries.map(e=>e.ref),previewState:()=>({toggles:Object.fromEntries(toggleStates),visible:previewSnapshot().entries.map(e=>e.ref),visibleGroups:[...previewSnapshot().visibleGroups],scroll:Object.fromEntries([...groupOffsets].map(([k,v])=>[k,{...v}])),playing:previewAnimationPlaying,animationFrame,pausedAnimations:[...pausedAnimations]})};
})();
