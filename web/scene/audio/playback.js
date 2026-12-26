'use strict';

function createSceneAudio({el,previewData}){
 const {clock,writePreviewLayoutInput}=ScenePreviewRuntime;
 const playingAudio=new Map(),audioCache=new Map();
 const MAX_CACHED_PREVIEWS=4;
 let allowHcaDecoder=false;
 const audioVolume={bgm:0.25,se:0.35},audioGeneration={bgm:0,se:0};
 let previewBgmName='',activeBgmName='',pendingBgm=null;
 const AUDIO_READY_TIMEOUT_MS=15000;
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
  if(audioCache.size>=MAX_CACHED_PREVIEWS)audioCache.delete(audioCache.keys().next().value);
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
  if(!type||type==='bgm'){cancelPendingBgm();ScenePreviewRuntime.current?.stop_preview_bgm();}
  if((!type||type==='se')&&ScenePreviewRuntime.current)ScenePreviewRuntime.current.clear_effects();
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
 function leavePreview(data,bgmReady){
  if(data){
   stopSceneAudio('se');
   if(!bgmReady){
    audioGeneration.bgm++;cancelPendingBgm();
    for(const entry of playingAudio.values())if(entry.type==='bgm')entry.carried=true;
   }
  }else stopSceneAudio();
 }
 function bindControls(){
  el('preview-bgm').onchange=event=>{previewBgmName=event.target.value;updateAudioControls();};
  el('bgm-play').onclick=()=>playSelectedPreviewBgm();
  el('bgm-stop').onclick=()=>stopSceneAudio('bgm');
  for(const kind of ['bgm','se'])el(kind+'-volume').oninput=event=>{updateAudioVolume(kind,Number(event.target.value));el(kind+'-volume-value').textContent=event.target.value+'%';};
 }
 function setHcaPermission(allowed){
  allowHcaDecoder=allowed;
  audioCache.clear();
 }
 return {
  playAttachedEffect,automaticPreviewBgm,audioSource,playSceneSound,pruneSceneAudio,
  stopSceneAudio,updateAudioControls,audioPreviewUri,audioPreviewData,playSelectedPreviewBgm,
  leavePreview,bindControls,setHcaPermission,
  get hcaAllowed(){return allowHcaDecoder;},
  volume:type=>audioVolume[type],
  clearCache:()=>audioCache.clear(),
  selectBgm(name){previewBgmName=name;},
  renameSelection(from,to){if(previewBgmName===from)previewBgmName=to;},
 };
}
