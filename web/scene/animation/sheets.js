'use strict';
function createSceneAnimationSheets({clock,frameFor,animationInfo,firstFrame,statusElement,active,request,redraw}){
 const MAX_ANIMATION_SHEETS=12, ANIMATION_POLL_MS=160;
 const animationSheets=new Map(),lastAnimationImage=new Map();
 function sceneAnimationStatus(){
  const status=statusElement();if(!status)return;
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
  const firstFrameReady=lastAnimationImage.has(stableKey),core=clock();
  const frame=forcedFrame===null&&!firstFrameReady?0:(forcedFrame??current);
  const total=core.preview_clip_duration(Number(info.duration))>>>0;
  // First frame is a separate one-frame request. Waiting for the full
  // 12-frame PNG previously delayed *all* animation feedback.
  const requestedFrame=firstFrameReady?frame:0;
  const start=core.preview_sheet_start(requestedFrame)>>>0;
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
    if(!active()||animationSheets.get(key)!==data)return;
    try{
     const result=await request({entry:{file:e.item.file,key:e.item.key},start,count});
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
     if(start===0)sceneAnimationFrame(e,0);
     const next=core.preview_sheet_prefetch(start,total);
     if(next)sceneAnimationFrame(e,next);
     sceneAnimationStatus();redraw();
    }catch(error){data.status='error';data.reason=error.message;sceneAnimationStatus();redraw();}
   };
   fetchSheet();
  }
  if(data.status==='ready'){
   const page=data.pages.find(part=>core.preview_sheet_crop(frame,part.start,part.count,part.columns,part.tileWidth,part.tileHeight));
   if(!page)return null;
   const out={status:'ready',image:page.image,width:data.width,height:data.height,bounds:data.bounds,
    crop:Array.from({length:4},(_,index)=>core.preview_sheet_crop_value(index)>>>0)};
   if(!firstFrameReady)firstFrame(e.key);
   lastAnimationImage.set(stableKey,out);
   return out;
  }
  return lastAnimationImage.get(stableKey)||null;
 }
 return {
  frame:sceneAnimationFrame,
  clear(){animationSheets.clear();lastAnimationImage.clear();}
 };
}
