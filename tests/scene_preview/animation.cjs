'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const vm=require('node:vm');
const {wasm,sceneCommand}=require('../scene_artifacts.cjs');
const {runtimeSource,setup,toggle,root}=require('./fixture.cjs');

test('reset discards stale animation metadata before scheduling a sheet',async()=>{
 const doc=root({});
 const info=[],sheets=[];
 const {editor}=setup(doc,{
  state:{route:'scene',doc:{data:doc}},
  document:{addEventListener(){},getElementById(){return null;}},
  api:(route,request)=>{
   if(route==='/api/scene/animation-info')return new Promise(resolve=>info.push(resolve));
   assert.equal(route,'/api/scene/animation-sheet');
   sheets.push(request);
   return new Promise(()=>{});
  },
 });
 const entry=editor.readEntries().find(asset=>asset.ref==='animation.effect');
 assert.equal(editor.sceneAnimationFrame(entry),null);
 editor.reset();
 assert.equal(editor.sceneAnimationFrame(entry),null);
 assert.equal(info.length,2);
 const metadata={movements:[{name:'idle',fps:60,duration:30,loop:true}]};
 const tick=()=>new Promise(resolve=>setImmediate(resolve));
 info[0](metadata);
 await tick();
 assert.equal(editor.sceneAnimationFrame(entry),null);
 assert.equal(sheets.length,0);
 info[1](metadata);
 await tick();
 assert.equal(editor.sceneAnimationFrame(entry),null);
 assert.equal(sheets.length,1);
 assert.equal(sheets[0].start,0);
});

test('embedded preview animation advances and each placement starts at its first ready frame',async()=>{
 const embedded={type:'show',asset:{group:'animation',name:'embedded',layer:0,
  data:{file:'./assets/embedded.ExportJson',key:'idle'}}};
 const doc=root({owner:toggle(true,[embedded])});
 delete doc.assets.animation.effect;
 doc.asset_order=doc.asset_order.filter(reference=>reference!=='animation.effect');
 const requests=[];
 let tick,paint,now=0,redraws=0,canvasMounted=true;
 const {editor}=setup(doc,{
  state:{route:'scene',doc:{data:doc}},
  AbortController,performance:{now:()=>now},
  Image:class {set src(_uri){queueMicrotask(()=>this.onload());}},
  document:{hidden:false,addEventListener(){},getElementById:id=>
   canvasMounted&&id==='scene-preview'?{}:null},
  setInterval(callback){tick=callback;return 1;},clearInterval(){},
  requestAnimationFrame(callback){paint=callback;redraws++;},
  async api(route,request){
   if(route==='/api/scene/animation-sheet'){
    const {start,count}=request;
    const page=(start,count,columns)=>({start,count,columns,tile_width:10,tile_height:20,image:'test-sheet'});
    return {start,count,width:10,height:20,pages:count>4?[page(start,4,2),page(start+4,count-4,3)]:[page(start,count,count)]};
   }
   requests.push(request.entry.file);
   assert.equal(route,'/api/scene/animation-info');
   return {movements:[{name:'idle',fps:60,duration:30,loop:true}]};
  },
 });
 try{
  editor.beginSceneAnimation();
  now=100;tick();
  assert.deepEqual(requests,['./assets/embedded.ExportJson']);
  await new Promise(resolve=>setImmediate(resolve));
  canvasMounted=false;paint();canvasMounted=true;
  const afterLoad=redraws;
  now=200;tick();
  assert.equal(redraws,afterLoad+1);
  const entry=editor.previewSnapshot().entries.find(asset=>asset.ref==='animation.embedded');
  assert.equal(editor.sceneAnimationFrame(entry),null);
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(editor.frameFor(entry),0);
  now=300;tick();
  const second={...entry,key:'another-placement'};
  assert.ok(editor.frameFor(second)>0);
  assert.equal(editor.sceneAnimationFrame(second).status,'ready');
  assert.equal(editor.frameFor(second),0);
  assert.ok(editor.frameFor(entry)>0);
  assert.deepEqual(Array.from(editor.sceneAnimationFrame(entry,4).crop),[10,20,10,20]);
  assert.deepEqual(Array.from(editor.sceneAnimationFrame(entry,5).crop),[0,0,10,20]);
  assert.deepEqual(Array.from(editor.sceneAnimationFrame(entry,8).crop),[0,20,10,20]);
  const core=editor.clock();
  assert.equal(core.preview_sheet_prefetch(0,1),0);
  assert.equal(core.preview_sheet_prefetch(0,2),1);
  assert.equal(core.preview_sheet_prefetch(1,12),0);
  assert.equal(core.preview_sheet_prefetch(1,13),12);
  assert.equal(core.preview_sheet_prefetch(12,30),0);
  assert.equal(core.preview_sheet_crop(5,1,4,2,10,20),0);
  assert.equal(core.preview_sheet_crop(1,1,4,0,10,20),0);
  assert.equal(core.preview_sheet_crop(2,1,4,2,0xffffffff,20),0);
  assert.equal(core.preview_placement_frame(1,2,60,30,1),0);
  assert.equal(core.preview_placement_frame(90,0,60,30,0),29);
  assert.equal(core.preview_placement_frame(91,0,60,30,1),1);
  for(const [before,after,epoch,fps,duration,loop] of [
   [0,1,2,60,30,1],[29,30,0,60,30,1],[30,60,0,60,30,1],
   [29,90,0,60,30,0],[5,6,1,24,30,0],[7,9,3,60,NaN,1]
  ]){
   const frame=t=>core.preview_placement_frame(t,epoch,fps,duration,loop);
   assert.equal(!!core.preview_placement_changed(before,after,epoch,fps,duration,loop),frame(before)!==frame(after));
  }
  const playback=editor.playback;
  playback.toggle();
  const atPause=playback.frame;
  now+=500;tick();
  assert.equal(playback.frame,atPause);
  playback.toggle();
  now+=100;tick();
  assert.equal(playback.frame,atPause+6);
  assert.equal(playback.togglePlacement(entry.key),false);
  assert.equal(editor.frameFor(entry),0);
  playback.rename(key=>'new/'+key);
  assert.deepEqual(Array.from(playback.pausedKeys()),['new/'+entry.key]);
  assert.equal(playback.togglePlacement('new/'+entry.key),true);
  assert.equal(editor.frameFor({...entry,key:'new/'+entry.key}),0);
  canvasMounted=false;tick();
  assert.equal(playback.running,false);
 }finally{editor.stopSceneAnimation();}
});

test('native sheet pages and WASM crops agree within the padded pixel budget',()=>{
 const context=vm.createContext({TextEncoder,TextDecoder,atob,window:{__SCENE_PREVIEW_WASM_B64__:wasm}});
 vm.runInContext(runtimeSource,context);
 const runtime=vm.runInContext('ScenePreviewRuntime',context),core=runtime.clock();
 for(const duration of [NaN,0,1,2,12,13,25.5,Infinity]){
  for(const frame of [0,1,11,12,23,0xffffffff]){
   const total=core.preview_clip_duration(duration)>>>0,start=core.preview_sheet_start(frame)>>>0;
   assert.deepEqual({...runtime.sheetRequest(frame,duration)},
    {start,count:core.preview_sheet_count(start,total),next:core.preview_sheet_prefetch(start,total)});
  }
 }
 const overflow={start:1,count:2,columns:2,tileWidth:0xffffffff,tileHeight:1};
 const partial=runtime.sheetFrames(1,2,[overflow]);
 assert.equal(partial.has(1),true);
 assert.equal(partial.has(2),false);
 assert.throws(()=>runtime.sheetFrames(0,13,[overflow]),/frame range/);
 const plan=(width,height,start,count)=>sceneCommand('animation-sheet-plan',{width,height,start,count});
 for(const [width,height,start,count] of [[513,385,1,11],[6000,2000,0,12],[2000,1300,20,6]]){
  const pages=plan(width,height,start,count);
  const frames=runtime.sheetFrames(start,count,pages.map(page=>({
   ...page,image:page,tileWidth:width,tileHeight:height
  })));
  assert.equal(frames.size,count);
  core.memory.grow(1);
  let frame=start;
  for(const page of pages){
   assert.equal(page.start,frame);
   assert.ok(page.size[0]<=8192&&page.size[1]<=8192&&page.size[0]*page.size[1]<=16777216);
   assert.equal(page.offsets.length,page.count);
   for(const offset of page.offsets){
    assert.equal(core.preview_sheet_crop(frame++,page.start,page.count,page.columns,width,height),1);
    const crop=Array.from({length:4},(_,index)=>core.preview_sheet_crop_value(index)>>>0);
    assert.deepEqual(crop,[...offset,width,height]);
    const tile=frames.get(frame-1);
    assert.equal(tile.image,page);
    assert.deepEqual(Array.from(tile.crop),crop);
    assert.ok(crop[0]+width<=page.size[0]&&crop[1]+height<=page.size[1]);
   }
  }
  assert.equal(frame,start+count);
 }
 assert.deepEqual(plan(2000,1300,20,6).map(page=>page.count),[4,2]);
 assert.throws(()=>plan(6000,4000,0,12),/シート画素数/);
});
test('Widget timing uses its authored seconds per frame and includes the last frame',()=>{
 const samples=[[0.125,7],[1/240,0],[60,2],[0,0],[61,5]];
 const result=sceneCommand('animation-widget-timings',samples);
 assert.deepEqual(result,[[8,8],[1,240],[3,1/60],null,null]);
});

test('preview movement layouts use shared end-exclusive duration and stable authored key order',()=>{
 const samples=[[0,[[5.75,1,1]]],[-2,[[8.25,-1],[2]]],[0,[]],[3,[[9]]],[3.5,[[9]]]];
 const result=sceneCommand('animation-movement-layouts',samples);
 assert.deepEqual(result,[[6,[[1,2,0]]],[9,[[1,0],[0]]],[1,[]],[3,[[0]]],[null,[[0]]]]);
});
