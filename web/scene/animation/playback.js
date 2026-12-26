'use strict';
function createScenePlayback({clock,active,entries,request,redraw}){
 const movements=new Map();
 let frame=0,playing=true,timer=null,lifecycle=null;
 let paused=new Set(),epochs=new Map();

 // Metadata is shared by file and motion, but playback starts separately for each placement.
 function movement(entry){
  const key=JSON.stringify([entry.item.file,entry.item.key]);
  const info=movements.get(key);
  if(info)return info.pending?null:info;
  const pending={pending:true};
  movements.set(key,pending);
  const fallback={duration:1,fps:60,loop:false};
  request(entry.item).then(result=>{
   if(movements.get(key)!==pending)return;
   const match=(result.movements||[]).find(m=>m.name===entry.item.key);
   movements.set(key,match||fallback);
   redraw();
  }).catch(error=>{
   if(movements.get(key)===pending)movements.set(key,{...fallback,error:error.message});
  });
  return null;
 }
 function frameFor(entry,info=movement(entry)){
  if(!info||paused.has(entry.key))return 0;
  return clock().preview_placement_frame(frame,epochs.get(entry.key)||0,
   Number(info.fps)||60,Number(info.duration),Number(Boolean(info.loop)));
 }
 function advance(next){
  if(next===frame)return;
  let changed=false;
  for(const entry of entries()){
   if(entry.group!=='animation'||paused.has(entry.key))continue;
   // Start all outstanding loads even after one placement has requested a repaint.
   const info=movement(entry);
   if(!info||changed)continue;
   changed=clock().preview_placement_changed(frame,next,epochs.get(entry.key)||0,
    Number(info.fps)||60,Number(info.duration),Number(Boolean(info.loop)));
  }
  frame=next;
  if(changed)redraw();
 }
 function stop(){
  if(timer!==null)clearInterval(timer);
  timer=null;
  lifecycle?.abort();lifecycle=null;
 }
 function begin(){
  stop();
  frame=0;
  clock().preview_seek(performance.now(),frame);
  lifecycle=new AbortController();
  const {signal}=lifecycle;
  let pagePresent=true;
  const foreground=()=>pagePresent&&!document.hidden;
  const update=()=>clock().preview_foreground(performance.now(),Number(foreground()));
  document.addEventListener('visibilitychange',update,{signal});
  window.addEventListener('pagehide',()=>{pagePresent=false;update();},{signal});
  window.addEventListener('pageshow',()=>{pagePresent=true;update();},{signal});
  update();
  timer=setInterval(()=>{
   if(!active()){stop();return;}
   if(playing&&foreground())advance(clock().preview_frame(performance.now()));
  },50);
 }
 function firstFrame(key){epochs.set(key,frame);}
 return {
  begin,stop,frameFor,movement,firstFrame,
  get running(){return timer!==null;},
  get playing(){return playing;},
  get frame(){return frame;},
  set frame(value){frame=value;},
  pausedKeys(){return [...paused];},
  toggle(){
   playing=!playing;
   if(playing)clock().preview_seek(performance.now(),frame);
  },
  togglePlacement(key){
   if(!paused.delete(key)){paused.add(key);return false;}
   firstFrame(key);return true;
  },
  enter(placements){
   paused.clear();epochs.clear();
   for(const entry of placements)if(entry.group==='animation')firstFrame(entry.key);
  },
  rename(renameKey){
   paused=new Set([...paused].map(renameKey));
   epochs=new Map([...epochs].map(([key,value])=>[renameKey(key),value]));
  },
  remove(key){paused.delete(key);epochs.delete(key);},
  reset(){
   stop();movements.clear();paused.clear();epochs.clear();
   playing=true;frame=0;
  }
 };
}
