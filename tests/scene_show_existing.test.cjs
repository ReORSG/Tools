'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const {execFileSync}=require('node:child_process');

const artifacts=execFileSync('cargo',['build','--offline','--locked','--release',
 '--target','wasm32-unknown-unknown','--bin','scene-preview-clock','--message-format=json'],
 {cwd:path.join(__dirname,'..'),encoding:'utf8'}).trim().split(/\r?\n/).map(line=>JSON.parse(line));
const wasm=fs.readFileSync(artifacts.find(entry=>entry.executable).executable).toString('base64');
const runtimeSource=['runtime/wasm.js','scene/runtime/wasm.js']
 .map(name=>fs.readFileSync(path.join(__dirname,'../web',name),'utf8')).join('\n');
const source=require('./scene_runtime.cjs');
const marker='return {render,reset,readEntries,';
assert.ok(source.includes(marker));
const instrumented=source.replace(marker,
 'return {clock,windowRaster,windowGeometryError,drawCanvas,previewHit,groupOffsets,imageFor,beginSceneAnimation,stopSceneAnimation:playback.stop,playback,sceneAnimationFrame,frameFor,editSceneAudioRegistration,audioPreviewData:audio.audioPreviewData,playSceneSound,playSelectedPreviewBgm:audio.playSelectedPreviewBgm,pruneSceneAudio,copyAsset,pasteAsset,updateSelection,updateIsometric,nudgePositions,editHandles,layerTree,previewSnapshot,switchPreviewToggle,applyInteraction,returnToEditedPreview,rewriteAssetReferences,rewriteTargetEvents,renameDocument,planDeletion,planDuplicate,planRootOrder,rewriteScrollEventReferences,normalized,render,reset,readEntries,clearPreviewPress,setPreviewPress:press=>{previewPress=press;},');
const show=target=>({type:'show_existing',target});
const hide=target=>({type:'hide',target});
const image=name=>({file:'./assets/'+name+'.png',px:12,py:34,sx:1,sy:1,rotate:0});
const toggle=(on,events=[],group)=>({default:on?'on':'off',events,...(group?{group}:{}),state:{off:image('off'),on:image('on')}});
const ref=(name,kind='image')=>'ui.'+kind+'.'+name;
const root=(toggles,images=['a','b','shared'])=>{
 const ui={image:Object.fromEntries(images.map(name=>[name,image(name)])),
  'toggle button':toggles,button:{action:{state:{idle:image('a'),'on push':image('b')}}},window:{}};
 return {scene:'source',assets:{ui,animation:{effect:{file:'./assets/effect.ExportJson',key:'idle'}}},
  asset_order:[...images.map(name=>ref(name)),...Object.keys(toggles).map(name=>ref(name,'toggle button')),ref('action','button'),'animation.effect'],
  critical:[ref('a')],prefetch:[ref('b')]};
};
const setup=(doc,globals={})=>{
 const context=vm.createContext({state:{doc:{data:doc}},TextEncoder,TextDecoder,requestAnimationFrame:()=>{},atob,
  window:{__SCENE_PREVIEW_WASM_B64__:wasm,addEventListener:()=>{}},document:{addEventListener:()=>{}},...globals});
 vm.runInContext(instrumented,context);
 const editor=vm.runInContext('SceneStudio',context);
 const visible=()=>Array.from(editor.previewSnapshot().entries,e=>e.ref);
 const click=name=>editor.switchPreviewToggle(editor.normalized().find(e=>e.group==='toggle button'&&e.name===name));
 return {editor,visible,click,runtime:vm.runInContext('ScenePreviewRuntime',context)};
};

test('Scene candidates preserve order across packets and discard interrupted requests',()=>{
 const context=vm.createContext({TextEncoder,TextDecoder,atob,window:{__SCENE_PREVIEW_WASM_B64__:wasm}});
 vm.runInContext(runtimeSource,context);
 const pick=vm.runInContext('ScenePreviewRuntime.sceneCandidates',context);
 const files=Array(4096).fill({path:'out/scene/z.json'});
 files.push({path:'out/scene/a.json'},{path:'out/scene/aux.json'},{path:'out/scene/\uD800.json'});
 assert.deepEqual(Array.from(pick(files)),['a','z']);
 assert.throws(()=>pick([...files,null]),/path/);
 assert.deepEqual(Array.from(pick([])),[]);
});

test('slice preview enables linear smoothing on the output and repeated tile',()=>{
 const contexts=[];
 const {editor}=setup(root({}),{document:{addEventListener(){},createElement(tag){
  assert.equal(tag,'canvas');
  const context={save(){},restore(){},translate(){},fillRect(){},drawImage(){},createPattern(){return {};}};
  contexts.push(context);
  return {getContext:()=>context};
 }}});
 const record={size:{width:11,height:8},slice:{left:1,right:1,top:0,bottom:0},
  fill:'repeat',slice_mode:'horizontal'};
 const image={};
 const raster=editor.windowRaster(record,{image,width:5,height:5});
 assert.equal(editor.windowRaster(record,{image,width:5,height:5}),raster);
 assert.notEqual(editor.windowRaster(record,{image,width:6,height:5}),raster);
 assert.ok(contexts.length>1);
 for(const ctx of contexts){
  assert.equal(ctx.imageSmoothingEnabled,true);
  assert.equal(ctx.imageSmoothingQuality,'low');
 }
});

test('slice preview rejects explicitly invalid modes and fills',()=>{
 const {editor}=setup(root({}));
 const record={size:{width:11,height:8},slice:{left:1,right:1,top:1,bottom:1}};
 const source={image:{},width:5,height:5};
 for(const slice_mode of [null,'diagonal']) {
  assert.throws(()=>editor.windowRaster({...record,slice_mode},source),/分割方式/);
 }
 for(const fill of [null,'mirror']) {
  assert.throws(()=>editor.windowRaster({...record,fill},source),/描画方式/);
 }
});

test('valid window geometry may exceed the preview raster limit',()=>{
 const {editor}=setup(root({}));
 const record={size:{width:8192,height:8192},slice:{left:1,right:1,top:1,bottom:1},sx:32,sy:32};
 const source={image:{},width:5,height:5};
 assert.equal(editor.windowGeometryError(record,source),'');
 assert.throws(()=>editor.windowRaster(record,source),/プレビューの描画サイズが上限/);
 assert.notEqual(editor.windowGeometryError({...record,sx:33},source),'');
});

test('window defaults and editor diagnostics use the shared geometry',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 assert.equal(core.window_new_defaults(3,7),1);
 assert.deepEqual(Array.from({length:4},(_,index)=>core.window_default_value(index)),[4,10,1,1]);
 assert.equal(core.window_new_defaults(2,7),0);
 assert.deepEqual(Array.from({length:4},(_,index)=>core.window_default_value(index)),[0,0,0,0]);
 assert.equal(core.window_default_border(100,20,0.5),4);
 const record={size:{width:11,height:8},slice:{left:1,right:1,top:1,bottom:1},sx:1,sy:1};
 assert.equal(editor.windowGeometryError(record,{width:5,height:5}),'');
 assert.match(editor.windowGeometryError({...record,size:{width:11.5,height:8}}),/整数/);
 assert.match(editor.windowGeometryError({...record,slice:{...record.slice,left:0}}),/各分割幅/);
 assert.match(editor.windowGeometryError({...record,slice_mode:'horizontal'}),/上・下分割/);
 assert.match(editor.windowGeometryError({...record,sx:0.02}),/1px未満/);
 assert.match(editor.windowGeometryError({...record,sx:0.2}),/中央領域/);
 assert.match(editor.windowGeometryError(record,{width:2,height:5}),/元画像の中央領域/);
 assert.notEqual(editor.windowGeometryError({...record,sx:NaN}),'');
 assert.equal(core.window_mode_edges(1,0,2,3,4,5,6),1);
 assert.deepEqual(Array.from({length:4},(_,index)=>core.window_mode_edge(index)),[5,2,0,0]);
 assert.equal(core.window_mode_edges(2,5,2,0,0,5,6),1);
 assert.deepEqual(Array.from({length:4},(_,index)=>core.window_mode_edge(index)),[0,0,6,6]);
 const pick=(mode,point)=>{
  const bytes=new TextEncoder().encode(JSON.stringify([mode,[10,15,20,25],[100,100],[200,200],point]));
  const ptr=core.preview_layout_buffer(bytes.length);
  new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
  return core.window_guide_pick();
 };
 assert.equal(pick(0,[20,40]),0);
 assert.equal(pick(2,[20,40]),2);
 assert.equal(pick(1,[100,40]),-1);
 assert.equal(pick(0,[34,100]),0);
 assert.equal(pick(0,[35,100]),-1);
 assert.equal(core.window_guide_drag(0,100,100,200,30,0.5,4),10);
 assert.equal(core.window_guide_drag(1,180,100,200,100,1,4),10);
 assert.equal(core.window_guide_drag(2,30,100,200,100,1,4),15);
 assert.ok(Number.isNaN(core.window_guide_drag(0,100,100,200,8,0.5,4)));
});

test('UV handle selection and dragging preserve bounded pixel crops',()=>{
 const {editor,runtime}=setup(root({})),core=editor.clock();
 core.preview_uv_projection(100,80,10,20,200,160);
 const rect=[20,20,40,30],result=()=>Array.from({length:4},(_,index)=>core.preview_uv_drag_value(index));
 assert.equal(core.preview_uv_handles(...rect),1);
 const overlay=runtime.uvOverlay({x:20,y:20,w:40,h:30});
 assert.deepEqual([overlay.left,overlay.top,overlay.right,overlay.bottom],[50,60,130,120]);
 const original=Array.from({length:16},(_,i)=>core.preview_uv_handle_value(i>>1,i%2));
 runtime.uvOverlay({x:1,y:2,w:3,h:4});
 assert.deepEqual(Array.from(overlay.points),original);
 const invalid=runtime.uvOverlay({x:1,y:2,w:100,h:4});
 assert.equal(invalid.points.length,0);
 assert.equal(invalid.right,212);
 assert.equal(core.preview_uv_handles(...rect),1);
 assert.deepEqual([core.preview_uv_handle_value(0,0),core.preview_uv_handle_value(0,1)],[50,60]);
 assert.deepEqual([core.preview_uv_handle_value(1,0),core.preview_uv_handle_value(1,1)],[90,60]);
 assert.equal(core.preview_uv_handle_pick(...rect,61,71),0);
 assert.equal(core.preview_uv_handle_pick(...rect,90,90),8);
 assert.equal(core.preview_uv_handle_pick(...rect,0,0),9);
 for(const [x,y,force] of [[90,90,0],[50,60,0],[90,90,1],[0,0,0]]){
  const mode=force?9:core.preview_uv_handle_pick(...rect,x,y);
  const pixel=(x,y)=>[0,1].map(axis=>core.preview_uv_pointer(x,y,axis));
  assert.equal(core.preview_uv_drag_begin(mode,...rect,...pixel(x,y)),1);
  assert.equal(core.preview_uv_drag_update(...pixel(230,169)),1);
  const expected=result();
  core.preview_uv_drag_end();
  assert.equal(runtime.uvDrag(230,169),null);
  assert.equal(core.preview_uv_start_at(...rect,x,y,force),1);
  assert.deepEqual(Object.values(runtime.uvDrag(230,169)),expected);
  core.preview_uv_drag_end();
 }
 assert.equal(core.preview_uv_drag_begin(8,...rect,40,35),1);
 assert.equal(core.preview_uv_drag_update(99,80),1);
 assert.deepEqual(result(),[60,50,40,30]);
 assert.equal(core.preview_uv_drag_begin(9,...rect,100,80),1);
 assert.equal(core.preview_uv_drag_update(100,80),1);
 assert.deepEqual(result(),[99,79,1,1]);
 assert.equal(core.preview_uv_drag_begin(9,...rect,80,60),1);
 assert.equal(core.preview_uv_drag_update(10,20),1);
 assert.deepEqual(result(),[10,20,70,40]);
 assert.equal(core.preview_uv_drag_begin(0,...rect,20,20),1);
 assert.equal(core.preview_uv_drag_update(100,80),1);
 assert.deepEqual(result(),[59,49,1,1]);
 assert.equal(core.preview_uv_drag_begin(3,...rect,60,35),1);
 assert.equal(core.preview_uv_drag_update(0,35),1);
 assert.deepEqual(result(),[20,20,1,30]);
 assert.equal(core.preview_uv_convert(100,80,1,...result()),1);
 assert.equal(core.preview_uv_value(4),0.2);
 assert.equal(core.preview_uv_value(6),0.21);
 const nudge=(field,direction,crop=rect)=>{
  assert.equal(core.preview_uv_nudge(100,80,field,direction,...crop),1);
  return Array.from({length:4},(_,index)=>core.preview_uv_value(index));
 };
 assert.deepEqual(nudge(0,1),[21,20,40,30]);
 assert.deepEqual(nudge(1,-1),[20,19,40,30]);
 assert.deepEqual(nudge(2,1),[20,20,41,30]);
 assert.deepEqual(nudge(3,-1),[20,20,40,29]);
 assert.deepEqual(nudge(4,1),[21,20,39,30]);
 assert.deepEqual(nudge(5,-1),[20,19,40,31]);
 assert.deepEqual(nudge(6,1),[20,20,41,30]);
 assert.deepEqual(nudge(7,-1),[20,20,40,29]);
 assert.deepEqual(nudge(0,-1,[0,0,1,1]),[0,0,1,1]);
 assert.deepEqual(nudge(4,1,[0,0,1,1]),[0,0,1,1]);
 assert.deepEqual(nudge(7,1,[99,79,1,1]),[99,79,1,1]);
 assert.deepEqual(nudge(0,1,[60,50,40,30]),[60,50,40,30]);
 assert.equal(core.preview_uv_nudge(100,80,8,1,...rect),0);
 assert.equal(core.preview_uv_nudge(100,80,0,1,99,79,2,1),0);
 assert.equal(core.preview_uv_drag_update(70,35),1);
 assert.deepEqual(result(),[20,20,50,30]);
 core.preview_uv_drag_end();
 assert.equal(core.preview_uv_drag_update(1,1),0);
});

test('button editing assembles both states through the shared appearance contract',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 const source=name=>({file:`./assets/${name}.png`,uv:{u0:0,v0:0,u1:1,v1:1}});
 const original={px:12,py:34,press_scale:0.8999999999999999,se:'tap',state:{idle:source('old_idle'),'on push':source('old_pressed')}};
 const replacements={idle:source('left'),'idle:repeat':source('middle'),'idle:right':source('right'),'on push':source('pressed')};
 const request={original,replacements,layouts:{idle:{mode:'separate'},'on push':{mode:'left'}},repeat_enabled:true,scale_enabled:true,width:240,percent:90,initial_percent:90};
 const edit=overrides=>{
  const bytes=new TextEncoder().encode(JSON.stringify({...request,...overrides}));
  const ptr=core.preview_layout_buffer(bytes.length);
  new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
  const length=core.preview_button_edit();
  return JSON.parse(new TextDecoder().decode(new Uint8Array(core.memory.buffer,core.preview_button_edit_bytes(),length)));
 };
 const repeated=edit();assert.equal(repeated.ok,true,repeated.error);
 assert.deepEqual(repeated.value.state.idle,{...source('left'),repeat:source('middle'),edge_layout:{mode:'separate',right:source('right')}});
 assert.deepEqual(repeated.value.state['on push'],repeated.value.state.idle);
 assert.equal(repeated.value.press_scale,original.press_scale);assert.equal(repeated.value.repeat_width,240);
 assert.equal(repeated.value.se,'tap');assert.equal(repeated.value.px,12);
 const single=edit({original:repeated.value,repeat_enabled:false,scale_enabled:false});
 assert.equal(single.ok,true,single.error);
 assert.deepEqual(single.value.state,{idle:source('left'),'on push':source('pressed')});
 assert.equal(Object.hasOwn(single.value,'repeat_width'),false);assert.equal(Object.hasOwn(single.value,'press_scale'),false);
 assert.equal(edit({width:0}).ok,false);assert.equal(edit({percent:1}).ok,false);
 assert.equal(edit({layouts:{idle:{mode:'both',left:0,right:1}}}).ok,false);
 assert.equal(edit({replacements:{idle:source('left'),'idle:repeat':source('middle')}}).ok,false);
 assert.equal(core.preview_button_split(5),1);
 assert.deepEqual([core.preview_button_split_value(0),core.preview_button_split_value(1)],[2,3]);
 assert.equal(core.preview_button_split(1),0);
});

test('preview drawing and coalesced pointer input respect the same scroll clip',()=>{
 const doc=root({},['a']);
 doc.assets.ui.button={};
 doc.assets.animation={};
 doc.asset_order=[ref('a')];
 doc.scroll_groups={clip:{px:12,py:34,width:32,height:32,scroll_x:true,scroll_y:true,members:doc.asset_order}};
 const clips=[],transforms=[];
 const context={
  imageSmoothingEnabled:false,imageSmoothingQuality:'high',
  save(){},restore(){},clearRect(){},fillRect(){},strokeRect(){},setLineDash(){},
  beginPath(){},clip(){},translate(){},
  rect(...args){clips.push(args);},
  transform(...args){transforms.push(args);},
 };
 const canvas={getContext:()=>context,getBoundingClientRect:()=>({left:17,top:43,width:640,height:360})};
 const {editor}=setup(doc,{
  document:{addEventListener(){},getElementById:id=>id==='scene-preview'?canvas:null},
  api:()=>new Promise(()=>{}),
 });
 editor.drawCanvas('preview',false);
 assert.equal(context.imageSmoothingEnabled,true);
 assert.equal(context.imageSmoothingQuality,'low');
 assert.deepEqual(clips,[[636,310,32,32]]);
 assert.deepEqual(transforms,[[1,0,0,1,652,326]]);
 const pointer=(x,y)=>({clientX:17+x/2,clientY:43+y/2,currentTarget:canvas});
 assert.equal(editor.previewHit(pointer(668,326))?.ref,ref('a'));
 assert.equal(editor.previewHit(pointer(669,326)),null);
 const inside=pointer(652,326);
 assert.equal(editor.previewHit({...inside,getCoalescedEvents:()=>[pointer(669,326)]},true),null);
 doc.scroll_groups.clip.scroll_y=false;
 editor.groupOffsets.set('clip',{x:50,y:75});
 clips.length=0;
 transforms.length=0;
 editor.drawCanvas('preview',false);
 assert.deepEqual(clips,[[636,310,32,32]]);
 assert.deepEqual(transforms,[[1,0,0,1,702,326]]);
 assert.equal(editor.previewHit(inside),null);
 assert.equal(editor.previewHit(pointer(655,326))?.ref,ref('a'));
 doc.scroll_groups.clip.px=-800;
 clips.length=0;
 transforms.length=0;
 editor.drawCanvas('preview',false);
 assert.deepEqual(clips,[]);
 assert.deepEqual(transforms,[]);
});

test('Scene image cache normalizes key order and distinguishes a changed UV',()=>{
 const doc=root({});
 const image=doc.assets.ui.image.a;
 const requests=[];
 const {editor}=setup(doc,{api:(route,request)=>{
  assert.equal(route,'/api/scene/image');
  requests.push(request.entry);
  return new Promise(()=>{});
 }});
 const read=uv=>editor.imageFor({group:'image',item:{...image,uv}});
 read({u0:0,v0:0,u1:1,v1:1});
 read({v1:1,u1:1,v0:0,u0:0});
 assert.equal(requests.length,1);
 read({v1:1,u1:0.5,v0:0,u0:0});
 assert.equal(requests.length,2);
});

test('normal button raster lookup depends on validation of its other state',()=>{
 const doc=root({});
 const button=doc.assets.ui.button.action;
 const requests=[];
 const {editor}=setup(doc,{api:(route,request)=>{
  assert.equal(route,'/api/scene/image');
  requests.push(request);
  return new Promise(()=>{});
 }});
 const entry={group:'button',item:button};
 editor.imageFor(entry);
 editor.imageFor(entry);
 assert.equal(requests.length,1);
 button.state['on push'].repeat=image('tile');
 editor.imageFor(entry);
 assert.equal(requests.length,2);
 assert.equal(requests[1].state,'normal');
});

test('Scene image cache ignores both late responses and late image decodes after reset',async()=>{
 const doc=root({});
 const entry={group:'image',item:doc.assets.ui.image.a};
 const requests=[],decoders=[];
 const {editor}=setup(doc,{
  state:{route:'scene',doc:{data:doc}},
  document:{addEventListener(){},getElementById(){return null;}},
  Image:class {set src(uri){decoders.push([uri,this]);}},
  api:()=>new Promise(resolve=>requests.push(resolve)),
 });
 const tick=()=>new Promise(resolve=>setImmediate(resolve));
 const result=image=>({image,width:10,height:12});
 assert.equal(editor.imageFor(entry),null);
 editor.reset();
 assert.equal(editor.imageFor(entry),null);
 requests[0](result('stale-response'));
 await tick();
 assert.deepEqual(decoders,[]);

 requests[1](result('stale-decode'));
 await tick();
 assert.equal(decoders[0][0],'stale-decode');
 editor.reset();
 assert.equal(editor.imageFor(entry),null);
 requests[2](result('current'));
 await tick();
 assert.equal(decoders[1][0],'current');
 decoders[1][1].onload();
 decoders[0][1].onload();
 assert.equal(editor.imageFor(entry).image,decoders[1][1]);
});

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
 const plan=(width,height,start,count)=>JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','animation-sheet-plan'],
  {cwd:path.join(__dirname,'..'),input:JSON.stringify({width,height,start,count}),encoding:'utf8'}));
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
test('clearing a preview press releases browser capture once',()=>{
 const released=[];
 const canvas={hasPointerCapture:id=>id===7,releasePointerCapture:id=>released.push(id)};
 const {editor}=setup(root({}),{document:{addEventListener:()=>{},getElementById:()=>canvas}});
 editor.setPreviewPress({id:7});
 editor.clearPreviewPress();
 editor.clearPreviewPress();
 editor.setPreviewPress({id:8});
 editor.clearPreviewPress();
 assert.deepEqual(released,[7]);
});
test('preview button requests audio only for its exact registered effect',async()=>{
 const doc=root({});
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const requests=[],notices=[];
 const {editor}=setup(doc,{
  notice(message){notices.push(message);},
  api(query){requests.push(query);return new Promise(()=>{});},
 });
 const button=editor.readEntries().find(entry=>entry.name==='action');
 editor.applyInteraction(button);
 assert.deepEqual(requests,[]);
 button.item.se='Click';
 editor.applyInteraction(button);
 assert.deepEqual(requests,[]);
 assert.match(notices.at(-1),/Click/);
 button.item.se='click';
 editor.applyInteraction(button);
 await new Promise(resolve=>setImmediate(resolve));
 assert.equal(requests.length,1);
 assert.match(requests[0],/click\.wav/);
});

test('audio preview revalidates cached bytes and shares pending requests',async()=>{
 const requests=[];
 const old={sha256:'a'.repeat(64),uri:'data:audio/wav;base64,AA=='};
 const changed={sha256:'b'.repeat(64),uri:'data:audio/wav;base64,AQ=='};
 const responses=[old,{sha256:old.sha256},changed];
 const {editor}=setup(root({}),{api:async query=>{requests.push(query);return responses.shift();}});
 const first=editor.audioPreviewData('assets/effect.wav');
 assert.equal(editor.audioPreviewData('assets/effect.wav'),first);
 assert.equal(await first,old);
 assert.equal(await editor.audioPreviewData('assets/effect.wav'),old);
 assert.equal(await editor.audioPreviewData('assets/effect.wav'),changed);
 assert.equal(requests.length,3);
 assert.ok(!requests[0].includes('known_sha256='));
 assert.ok(requests[1].endsWith('known_sha256='+old.sha256));
});
test('editing an effect source while playback starts discards the old player',async()=>{
 const doc=root({});
 doc.assets.se={click:{file:'./assets/old.wav'}};
 let onStart,finishStart;
 const starting=new Promise(resolve=>{onStart=resolve;});
 class Audio extends EventTarget {
  play(){
   onStart(this);
   return new Promise(resolve=>{finishStart=resolve;});
  }
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{
  Audio,notice(){},state:{route:'scene',doc:{data:doc}},
  document:{addEventListener(){},getElementById(){return null;}},
  api:async()=>({uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)}),
 });
 const pending=editor.playSceneSound('click');
 const player=await starting;
 doc.assets.se.click.file='./assets/new.wav';
 finishStart();
 await pending;
 assert.equal(player.paused,true);
 assert.equal(player.src,'');
});

test('preview keeps music outside the effect limit and releases terminal players',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const players=[];
 class Audio extends EventTarget {
  constructor(uri){super();this.src=uri;this.readyState=3;this.paused=true;players.push(this);}
  play(){this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},
  state:{route:'scene',doc:{data:doc}},
  api:async()=>({uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)}),
 });
 await editor.playSceneSound('theme','bgm');
 await Promise.all(Array.from({length:6},()=>editor.playSceneSound('click')));
 const [music,effect]=players;
 assert.equal(players.length,6);
 assert.equal(music.paused,false);
 effect.dispatchEvent(new Event('error'));
 assert.equal(effect.src,'');
 await editor.playSceneSound('click');
 assert.equal(players.length,7);
 effect.dispatchEvent(new Event('ended'));
 await editor.playSceneSound('click');
 assert.equal(players.length,7);
 assert.equal(music.paused,false);
});

test('preview navigation with no selected BGM keeps music and stops effects',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const players=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},
  state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>operation==='/api/scene/preview-open'?{data:{...root({}),scene:request.name},layers:root({}).asset_order}:
   {uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)},
 });
 await editor.playSceneSound('theme','bgm');
 await editor.playSceneSound('click');
 const [music,effect]=players;
 assert.equal(music.paused,false);
 assert.equal(effect.paused,false);
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'next'}}},true);
 editor.pruneSceneAudio();
 assert.equal(music.paused,false);
 assert.equal(music.loop,true);
 assert.equal(effect.paused,true);
 editor.returnToEditedPreview();
 assert.equal(music.paused,true);
});
test('preview navigation adopts selected BGM only after preparation succeeds',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 const players=[],attempts=[],notices=[],requests=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){attempts.push(this.muted);this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice:message=>notices.push(message),
  document:{addEventListener(){},getElementById(){return null;}},state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>{
   if(operation==='/api/scene/preview-open'){
    const result=root({},[request.name]);
    result.scene=request.name;
    result.assets.bgm={[request.name]:{file:`./assets/${request.name}.wav`}};
    return {data:result,layers:result.asset_order};
   }
   if(request.name==='broken')throw Error('cannot decode');
   requests.push([request.name,request.playing]);
   const sha256=(['different','expired'].includes(request.name)?'b':'a').repeat(64);
   if(request.playing===sha256){
    if(request.name==='expired')players.at(-1).paused=true;
    return {sha256,retain_bgm:true};
   }
   return {uri:'data:audio/wav;base64,AA==',sha256};
  },
 });
 const open=name=>editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:name}}},true);
 await editor.playSceneSound('theme','bgm');
 await open('same');
 assert.ok(editor.previewOrder().includes(ref('same')));
 assert.equal(players.length,1);
 await open('broken');
 assert.ok(editor.previewOrder().includes(ref('same')));
 assert.match(notices.at(-1),/cannot decode/);
 assert.equal(players[0].paused,false);
 await open('different');
 assert.ok(editor.previewOrder().includes(ref('different')));
 assert.deepEqual(attempts,[true,true]);
 assert.equal(players[0].paused,true);
 assert.equal(players[1].muted,false);
 await open('expired');
 assert.ok(editor.previewOrder().includes(ref('expired')));
 assert.deepEqual(requests.slice(-2),[['expired','b'.repeat(64)],['expired',undefined]]);
 assert.equal(players.length,3);
});
test('an explicit play resumes only the current preview BGM after permission denial',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 let allowPlayback=true,reads=0;
 const players=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){if(!allowPlayback)throw new DOMException('Blocked','NotAllowedError');this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>{
   if(operation==='/api/scene/preview-open'){
    if(request.name==='missing')throw Error('destination unavailable');
    const result=root({},[request.name]);
    result.scene=request.name;
    result.assets.bgm={[request.name]:{file:`./assets/${request.name}.wav`}};
    return {data:result,layers:result.asset_order};
   }
   reads++;
   return {uri:'data:audio/wav;base64,AA==',sha256:(request.name==='theme'?'a':'b').repeat(64)};
  },
 });
 await editor.playSceneSound('theme','bgm');
 allowPlayback=false;
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'next'}}},true);
 assert.ok(editor.previewOrder().includes(ref('next')));
 assert.equal(players[0].paused,false);
 assert.equal(players[1].paused,true);
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'missing'}}},true);
 assert.ok(editor.previewOrder().includes(ref('next')));
 allowPlayback=true;
 await editor.playSelectedPreviewBgm('next');
 assert.equal(reads,2);
 assert.equal(players[0].paused,true);
 assert.equal(players[1].paused,false);
 assert.equal(players[1].muted,false);
});
test('isometric edits apply the projected state only when valid',()=>{
 const {editor}=setup(root({}));
 const iso={x:-2.5,y:7.5,z:2,tile_width:128,tile_height:64,snap:true};
 const record={px:13,py:29,isometric:iso};
 assert.equal(editor.updateIsometric(record,{...iso,tile_width:0},false),false);
 assert.deepEqual(record,{px:13,py:29,isometric:iso});
 assert.equal(editor.updateIsometric(record,iso,false),true);
 assert.deepEqual([record.isometric.x,record.isometric.y,record.px,record.py],[-2,8,-640,-64]);
});
test('transform handles use projected corners and preserve hit priority at zoom boundaries',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 const g={px:12,py:-8,sx:2,sy:1,r:0,flipX:false,flipY:false,bounds:[-10,-20,10,20]};
 const h=editor.editHandles(g);
 assert.deepEqual(Array.from(h.top),[652,348]);
 assert.deepEqual(Array.from(h.rotation),[652,293]);
 assert.equal(core.editor_handle_hit(652,307,1),4);
 assert.equal(core.editor_handle_hit(652,307.01,1),-1);
 assert.equal(core.editor_handle_hit(...h.corners[0],1),0);
 assert.equal(core.editor_handle_hit(h.corners[0][0]+7,h.corners[0][1],2),0);
 assert.equal(core.editor_handle_hit(h.corners[0][0]+7.01,h.corners[0][1],2),-1);
 const reflected=editor.editHandles({...g,r:Math.PI/2,flipY:true});
 assert.ok(Math.abs(reflected.rotation[0]-727)<1e-9);
 assert.ok(Math.abs(reflected.rotation[1]-368)<1e-9);
 assert.equal(core.editor_handle_hit(...reflected.rotation,1),4);
 const collapsed=editor.editHandles({...g,bounds:[0,0,0,0]});
 assert.deepEqual(Array.from(collapsed.rotation),[652,368]);
 assert.equal(core.editor_handle_hit(...collapsed.rotation,1),4);
});

test('layer tree retains authored order and the first draft membership without copying records',()=>{
 const doc=root({},['a','b','c','d']);
 doc.scroll_groups={later:{members:['ui.image.c','ui.image.d']},first:{members:['ui.image.a','ui.image.c']},empty:{members:['ui.image.unknown']}};
 const {editor}=setup(doc);
 const entries=editor.readEntries();
 const describe=nodes=>Array.from(nodes,node=>node.kind==='scroll'?[node.name,Array.from(node.children,entry=>entry.ref)]:node.entry.ref);
 const tree=editor.layerTree(entries);
 assert.deepEqual(describe(tree),[['first',['ui.image.a']], 'ui.image.b', ['later',['ui.image.c','ui.image.d']], 'ui.button.action','animation.effect',['empty',[]]]);
 assert.equal(tree[0].children[0],entries[0]);
 assert.equal(tree[2].children[0],entries[2]);
 const replacement={...entries[0],item:{...entries[0].item,px:99}};
 assert.equal(editor.layerTree([replacement,...entries.slice(1)])[0].children[0],replacement);
 doc.scroll_groups.later.members=['ui.image.d'];
 assert.deepEqual(describe(editor.layerTree(entries)),[['first',['ui.image.a','ui.image.c']], 'ui.image.b', ['later',['ui.image.d']], 'ui.button.action','animation.effect',['empty',[]]]);
 assert.deepEqual(Array.from(doc.asset_order),Array.from(entries,entry=>entry.ref));
});

test('transform fields and new placement use the editor scale and grid limits',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 assert.equal(core.editor_transform_input(1000000,0),1000000);
 assert.ok(Number.isNaN(core.editor_transform_input(1000001,0)));
 assert.ok(Number.isNaN(core.editor_transform_input(Infinity,0)));
 assert.equal(core.editor_transform_input(0.02,1),0.02);
 assert.equal(core.editor_transform_input(32,1),32);
 assert.ok(Number.isNaN(core.editor_transform_input(0.019,1)));
 assert.ok(Number.isNaN(core.editor_transform_input(32.01,1)));
 assert.equal(core.editor_transform_input(-180,2),-Math.PI);
 assert.equal(core.editor_rotation_degrees(-Math.PI),-180);
 assert.equal(core.editor_scale_wheel(1.24,1),1.3);
 assert.equal(core.editor_scale_wheel(1.24,0),1.1);
 assert.equal(core.editor_scale_wheel(0.02,0),0.02);
 assert.equal(core.editor_scale_wheel(32,1),32);
 assert.equal(core.editor_spawn_position(-15,10,0),-10);
 assert.equal(core.editor_spawn_position(15,10,1),20);
 assert.equal(core.editor_spawn_position(638,10,0),640);
 assert.equal(core.editor_spawn_position(-400,10,1),-360);
 assert.ok(Number.isNaN(core.editor_spawn_position(10,0,0)));
});
test('editor camera pan and zoom preserve logical coordinates and marquee bounds',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 assert.equal(core.editor_camera_pan(10,20,640,2,0),30);
 assert.equal(core.editor_camera_pan(-10,20,180,2,1),30);
 assert.equal(core.editor_camera_pan(1270,20,640,1,0),1280);
 assert.equal(core.editor_camera_pan(-710,-20,180,1,1),-720);
 assert.equal(core.editor_camera_zoom(1,0),0.8);
 assert.equal(core.editor_camera_zoom(1,1),1.25);
 assert.equal(core.editor_camera_zoom(1,2),0.9);
 assert.equal(core.editor_camera_zoom(1,3),1.1);
 assert.equal(core.editor_camera_zoom(0.25,0),0.25);
 assert.equal(core.editor_camera_zoom(3.9,3),4);
 core.editor_camera(2,30,30);
 core.editor_client_pointer(350,190,0,0,640,360);
 assert.deepEqual(Array.from({length:4},(_,i)=>core.editor_pointer_value(i)),[640,340,-0,20]);
 core.editor_marquee_rect(660,390,620,360);
 assert.deepEqual(Array.from({length:4},(_,i)=>core.editor_marquee_rect_value(i)),[620,360,40,30]);
 const input=new TextEncoder().encode(JSON.stringify([[660,390],[620,360],[
  [[0,0,1,1,0],[false,false],[-20,-20,20,20],null],
  [[100,0,1,1,0],[false,false],[-20,-20,20,20],null]
 ]]));
 const ptr=core.preview_layout_buffer(input.length);
 new Uint8Array(core.memory.buffer,ptr,input.length).set(input);
 assert.equal(core.editor_marquee_pick(),1);
 assert.equal(core.editor_marquee_index(0),0);
});

test('scroll editor handles and drag positions respect camera and grid bounds',()=>{
 const {editor}=setup(root({})),core=editor.clock();
 core.editor_camera(2,0,0);
 const handle=()=>Array.from({length:4},(_,index)=>core.editor_scroll_handle_value(index));
 assert.equal(core.editor_scroll_handle(950,185,40,30,0.5,200),1);
 assert.deepEqual(handle(),[850,180,110,11]);
 assert.equal(core.editor_scroll_handle_hit(960,191),1);
 assert.equal(core.editor_scroll_handle_hit(960.01,191),0);
 assert.equal(core.editor_scroll_handle(961,185,40,30,0.5,200),0);
 assert.equal(core.editor_scroll_handle_hit(960,191),0);
 assert.equal(core.editor_scroll_handle(300,300,30,40,0.5,30),1);
 assert.deepEqual(handle(),[320,289,30,11]);
 assert.equal(core.editor_scroll_border_hit(100,200,100,80,97.5,240,0.5),1);
 assert.equal(core.editor_scroll_border_hit(100,200,100,80,97.49,240,0.5),0);
 assert.equal(core.editor_scroll_border_hit(100,200,100,80,150,240,0.5),0);
 assert.equal(core.editor_scroll_drag_moved(0,2.99),0);
 assert.equal(core.editor_scroll_drag_moved(0,3),1);
 assert.equal(core.editor_scroll_drag_position(12.3,0.00000001,1,10),12.3);
 assert.equal(core.editor_scroll_drag_position(-20,5,1,10),-10);
 assert.equal(core.editor_scroll_drag_position(12.3,2.5,0,10),14.8);
 assert.equal(core.editor_scroll_drag_position(999999,10,0,1),1000000);
});

test('keyboard movement preserves a shared displacement and rejects invalid batches',()=>{
 const {editor}=setup(root({}));
 const iso={x:0,y:0,z:0,tile_width:128,tile_height:64,snap:true};
 const rows=[{item:{px:0,py:0,isometric:iso}},{item:{px:10,py:20}}];
 const move=(entries,dx,dy,large=false,typed=null)=>JSON.parse(JSON.stringify(editor.nudgePositions(entries,dx,dy,large,typed)));
 assert.deepEqual(move(rows,1,0),[[[128,0],[1,-1,0]],[[138,20],null]]);
 assert.deepEqual(move(rows,0,-1,true),[[[0,-640],[10,10,0]],[[10,-620],null]]);
 assert.deepEqual(move([rows[1]],0,1,false,[1,30]),[[[10,31],null]]);
 assert.equal(move([...rows,{item:{px:999999,py:0}}],1,0),null);
 assert.equal(move([...rows,{item:{px:0,py:0,isometric:{...iso,tile_width:256}}}],1,0),null);
 assert.equal(move([rows[1]],1,0,false,[0,NaN]),null);
 assert.deepEqual(rows[0].item,{px:0,py:0,isometric:iso});
});
test('button preview resolves conditions and loads only the preview Scene',async()=>{
 const doc=root({});
 const button=doc.assets.ui.button.action;
 const notices=[];
 const field={value:''};
 const requests=[];
 let finishFirst;
 let criticalReady=false;
 const destination=root({},['destination']);
 destination.scene='another_scene';
 destination.assets.background={main:image('backdrop')};
 const requestedImages=[],drawnImages=[];
 const context={save(){},restore(){},clearRect(){},fillRect(){},strokeRect(){},setLineDash(){},transform(){},
  drawImage(image){drawnImages.push(image.src);}};
 const canvas={getContext:()=>context};
 const state={route:'scene', doc:{data:doc}, dirty:true, history:[{data:root({})}], future:[]};
 const {editor}=setup(doc,{notice:message=>notices.push(message),
  Image:class {set src(value){this.source=value;this.onload();}get src(){return this.source;}},
  state,async api(path,data){
   if(path==='/api/scene/image'){
    requestedImages.push(data.group);
    return {image:data.group,width:64,height:64};
   }
   requests.push([path,data.name]);
   if(data.name==='first_scene')return new Promise(resolve=>{finishFirst=resolve;});
   if(data.name==='missing_scene')throw Error('destination unavailable');
   return {data:destination,layers:['background.main',...destination.asset_order.slice().reverse()],
    resource_readiness:{critical_ready:criticalReady},findings:[{severity:'warning',message:'ゲーム用の素材が不足しています。'}]};
  },
  document:{addEventListener(){},getElementById:id=>id==='scene-preview-condition'?field:id==='scene-preview'?canvas:null}});
 const click=navigate=>editor.applyInteraction(editor.readEntries().find(entry=>entry.name==='action'),navigate);
 button.transition={mode:'normal',scene:'another_scene'};
 click();
 assert.match(notices.at(-1),/シーン遷移要求.*another_scene/);
 button.transition={mode:'conditional',routes:[{condition:'First',scene:'first_scene'},
  {condition:'Second',scene:'another_scene'}]};
 click();
 assert.match(notices.at(-1),/一致する遷移先がありません/);
 field.value='Second';
 click();
 assert.equal(notices.at(-1),'シーン遷移要求：another_scene');
 field.value='second';
 click();
 assert.match(notices.at(-1),/一致する遷移先がありません/);
 editor.previewOrder();
 const before=structuredClone(state);
 field.value='First';
 const old=click(true);
 field.value='Second';
 await click(true);
 finishFirst({data:root({},['stale']),findings:[{severity:'warning',message:'古い要求'}]});
 await old;
 assert.match(notices.at(-1),/^プレビュー：another_scene.*ゲーム開始に必要な素材・設定を確認できません/);
 assert.deepEqual(requests,[['/api/scene/preview-open','first_scene'],['/api/scene/preview-open','another_scene']]);
 assert.ok(Array.from(editor.previewSnapshot().entries,entry=>entry.ref).includes(ref('destination')));
 assert.deepEqual(Array.from(editor.previewSnapshot().ordered,entry=>entry.ref),[...destination.asset_order].reverse());
 assert.ok(!editor.readEntries().some(entry=>entry.ref===ref('destination')));
 editor.drawCanvas('preview',false);
 assert.equal(requestedImages[0],'background');
 assert.ok(requestedImages.includes('image'));
 await new Promise(resolve=>setImmediate(resolve));
 editor.drawCanvas('preview',false);
 assert.equal(drawnImages[0],'background');
 assert.ok(drawnImages.includes('image'));
 assert.deepEqual(state,before);
 editor.returnToEditedPreview();
 assert.ok(editor.previewOrder().includes(ref('shared')));
 assert.deepEqual(state,before);
 criticalReady=true;
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'another_scene'}}},true);
 assert.deepEqual(requests.at(-1),['/api/scene/preview-open','another_scene']);
 assert.match(notices.at(-1),/^プレビュー：another_scene.*警告 1 件/);
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'missing_scene'}}},true);
 assert.equal(notices.at(-1),'destination unavailable');
 assert.ok(editor.previewOrder().includes(ref('destination')));
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'wrong_scene'}}},true);
 assert.equal(notices.at(-1),'シーン名と遷移先が一致しません。');
 assert.ok(editor.previewOrder().includes(ref('destination')));
 assert.deepEqual(state,before);
 button.transition={mode:'normal',scene:'a'.repeat(121)};
 click();
 assert.equal(notices.at(-1),'ゲーム用の遷移先シーン名が不正です。');
});
test('only the newest preview route from the current source can publish',async()=>{
 const doc=root({});
 const state={route:'scene',doc:{data:doc}};
 const destination={...root({},['destination']),scene:'destination'};
 const pending=new Map();
 const {editor}=setup(doc,{state,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},
  api:(_,request)=>new Promise(resolve=>pending.set(request.name,resolve)),
 });
 const open=(scene='destination')=>editor.applyInteraction({group:'background',
  item:{transition:{mode:'normal',scene}}},true);
 const response={data:destination,layers:destination.asset_order};
 const changed=open();
 state.doc.data.assets.ui.button.action.px=42;
 state.doc.editRevision=1;
 pending.get('destination')(response);
 await changed;
 assert.ok(!editor.previewOrder().includes(ref('destination')));
 const undone=open();
 state.doc.data=structuredClone(doc);
 pending.get('destination')(response);
 await undone;
 assert.ok(!editor.previewOrder().includes(ref('destination')));
 const current=open();
 pending.get('destination')(response);
 await current;
 assert.ok(editor.previewOrder().includes(ref('destination')));
 const older=open('older');
 const newer=open('newer');
 const stale={...root({},['older']),scene:'older'};
 pending.get('older')({data:stale,layers:stale.asset_order});
 await older;
 assert.ok(editor.previewOrder().includes(ref('destination')));
 const next={...root({},['newer']),scene:'newer'};
 pending.get('newer')({data:next,layers:next.asset_order});
 await newer;
 assert.ok(editor.previewOrder().includes(ref('newer')));
 assert.ok(!editor.previewOrder().includes(ref('older')));
});
test('a pending preview route redraws scroll commands even if the destination cannot open',async()=>{
 const doc=root({owner:toggle(true,[{type:'show_scroll_group',group:'panel'}])});
 const button=doc.assets.ui.button.action;
 button.events=[{type:'hide_scroll_group',group:'panel'}];
 button.transition={mode:'normal',scene:'missing_scene'};
 doc.scroll_groups={panel:{members:[ref('a')]}};
 let rejectDestination,redraws=0;
 const notices=[];
 const {editor,visible}=setup(doc,{
  state:{route:'scene',doc:{data:doc}},notice:message=>notices.push(message),
  requestAnimationFrame:()=>{redraws++;},
  api:()=>new Promise((_,reject)=>{rejectDestination=reject;}),
 });
 assert.ok(visible().includes(ref('a')));
 const pending=editor.applyInteraction(editor.readEntries().find(entry=>entry.name==='action'),true);
 assert.ok(!visible().includes(ref('a')));
 assert.equal(redraws,1);
 rejectDestination(Error('destination unavailable'));
 await pending;
 assert.equal(notices.at(-1),'destination unavailable');
 assert.ok(!visible().includes(ref('a')));
});
test('draft root order retains unlisted registries in source order',()=>{
 const doc=root({},['zebra','alpha','middle']);
 doc.asset_order=[ref('zebra'),ref('middle'),ref('zebra'),ref('missing')];
 const {editor}=setup(doc);
 assert.deepEqual(Array.from(editor.readEntries(),entry=>entry.ref),[
  ref('middle'),ref('zebra'),ref('alpha'),ref('action','button'),'animation.effect',
 ]);
 doc.asset_order=[ref('alpha')];
 assert.deepEqual(Array.from(editor.readEntries(),entry=>entry.ref),[
  ref('alpha'),ref('zebra'),ref('middle'),ref('action','button'),'animation.effect',
 ]);
 doc.assets.ui.image.invalid=null;
 doc.assets.ui.image['']=image('unnamed');
 const entries=editor.readEntries(doc,false);
 assert.deepEqual(Array.from(entries,entry=>entry.ref),[
  ref('zebra'),ref('alpha'),ref('middle'),'ui.image.',ref('action','button'),'animation.effect',
 ]);
 assert.equal(entries[0].item,doc.assets.ui.image.zebra);
 const replacement=image('replacement');doc.assets.ui.image.zebra=replacement;
 assert.equal(editor.readEntries(doc,false)[0].item,replacement);
});
test('root layer moves retain absolute slots for nested embedded layers',async()=>{
 const nested={group:'image',name:'nested',layer:3,data:image('nested')};
 const child={group:'toggle button',name:'child',layer:1,data:toggle(true,[{type:'show',asset:nested}])};
 const doc=root({owner:toggle(true,[{type:'show',asset:child}])},['a','b']);
 const before=JSON.stringify(doc);
 const {editor}=setup(doc,{api:(operation,request)=>{
  assert.equal(operation,'/api/scene/reorder-roots');
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','reorder-roots'],{
   cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8'
  }));
 }});
 const order=await editor.planRootOrder(editor.readEntries(),0,3);
 assert.deepEqual(Array.from(editor.previewSnapshot().ordered,entry=>entry.ref),
  [ref('a'),ref('child','toggle button'),ref('b'),ref('nested'),
   ref('owner','toggle button'),ref('action','button'),'animation.effect']);
 assert.deepEqual(Array.from(order,entry=>entry.ref),
  [ref('b'),ref('child','toggle button'),ref('owner','toggle button'),ref('nested'),
   ref('action','button'),ref('a'),'animation.effect']);
 assert.equal(JSON.stringify(doc),before);
 nested.layer=child.layer;
 assert.deepEqual(Array.from(editor.previewSnapshot().ordered,entry=>entry.ref),
  [ref('a'),ref('child','toggle button'),ref('b'),ref('owner','toggle button'),
   ref('action','button'),'animation.effect',ref('nested')]);
});
test('normal button gating starts closed and a latched hide overrides a toggle',()=>{
 const doc=root({owner:toggle(true,[{type:'show_scroll_group',group:'mixed'}])});
 doc.assets.ui.button.action.events=[{type:'show_scroll_group',group:'buttonOnly'},
  {type:'hide_scroll_group',group:'mixed'}];
 doc.scroll_groups={buttonOnly:{members:[ref('a')]},mixed:{members:[ref('b')]}};
 const {editor,visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('a')));
 assert.ok(visible().includes(ref('b')));
 editor.applyInteraction(editor.readEntries().find(entry=>entry.name==='action'));
 assert.ok(visible().includes(ref('a')));
 assert.ok(!visible().includes(ref('b')));
 click('owner');click('owner');
 assert.ok(!visible().includes(ref('b')));
});
test('normal button rejects the whole batch when a scroll group is missing',()=>{
 const doc=root({});
 doc.assets.ui.button.action.events=[{type:'show_scroll_group',group:'closed'},
  {type:'hide_scroll_group',group:'missing'}];
 doc.scroll_groups={closed:{members:[ref('a')]}};
 const notices=[];
 const {editor,visible}=setup(doc,{notice:message=>notices.push(message)});
 assert.ok(!visible().includes(ref('a')));
 editor.applyInteraction(editor.readEntries().find(entry=>entry.name==='action'));
 assert.ok(!visible().includes(ref('a')));
 assert.match(notices.at(-1),/スクロールグループ.*不正/);
 doc.assets.ui.button.action.events=null;
 doc.assets.ui.button.action.transition={mode:'normal',scene:'next'};
 const before=visible();
 const previousNotices=notices.length;
 editor.applyInteraction(editor.readEntries().find(entry=>entry.name==='action'));
 assert.deepEqual(visible(),before);
 assert.equal(notices.length,previousNotices+1);
 assert.match(notices.at(-1),/スクロールグループ.*不正/);
});
function usePublishedReferences(doc) {
 for (const [key,value] of Object.entries(doc)) {
  if (key==='file' && typeof value==='string') {
   doc[key]={name:path.posix.basename(value),sha256:'a'.repeat(64)};
  } else if (value && typeof value==='object') {
   usePublishedReferences(value);
  }
 }
}

test('duplicate assigns new embedded names and rewrites only internal targets',async()=>{
 const child={group:'image',name:'panel',layer:1,critical:false,prefetch:false,data:image('panel')};
 const owner={...image('owner'),...toggle(true,[{type:'show',asset:child},hide(ref('panel')),show(ref('a'))],'tabs'),
  texts:[{text:'label'}]};
 const doc={...root({owner},['a','b']),version:2,scene:'home'};
 doc.scroll_groups={list:{px:0,py:0,width:100,height:100,scroll_x:false,scroll_y:true,
  members:[ref('owner','toggle button')]}};
 usePublishedReferences(doc);
 const before=JSON.stringify(doc);
 const {editor}=setup(doc,{clone:structuredClone,api:(operation,request)=>{
  assert.equal(operation,'/api/scene/duplicate-root');
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','duplicate-root'],{
   cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8'
  }));
 }});
 const entry=editor.readEntries().find(item=>item.name==='owner');
 const plan=await editor.planDuplicate(doc,entry,'owner_copy',{[ref('panel')]:'panel_copy'});
 const copy=plan.record;
 const copyRef=ref('owner_copy','toggle button');
 assert.deepEqual(plan.asset_order,[...doc.asset_order,copyRef]);
 assert.deepEqual(plan.scroll_groups.list.members,[ref('owner','toggle button'),copyRef]);
 assert.equal(copy.group,undefined);
 assert.deepEqual([copy.px,copy.py],[44,2]);
 assert.equal(copy.events[0].asset.name,'panel_copy');
 assert.equal(copy.events[0].asset.layer,doc.asset_order.length+1);
 assert.equal(copy.events[1].target,ref('panel_copy'));
 assert.equal(copy.events[2].target,ref('a'));
 assert.deepEqual(copy.texts,owner.texts);
 assert.equal(JSON.stringify(doc),before);
});
test('paste uses the copied snapshot and commits once',async()=>{
 const doc={...root({owner:toggle(true,[show(ref('a')),hide(ref('source_only'))])},
  ['a','b','source_only']),version:2,scene:'home'};
 Object.assign(doc.assets.ui['toggle button'].owner,{px:0,py:0,sx:1,sy:1,rotate:0});
 const group={px:0,py:0,width:100,height:100,scroll_x:false,scroll_y:true};
 doc.scroll_groups={zebra:{...group,members:[ref('a')]},alpha:{...group,members:[ref('b')]}};
 usePublishedReferences(doc);
 const history=[];
 const {editor}=setup(doc,{clone:structuredClone,notice(){},
  document:{addEventListener(){},getElementById:()=>null,querySelector:()=>null},
  changeDoc(fn){history.push(structuredClone(doc));fn(doc);},
  api(operation,request){
   assert.equal(operation,'/api/scene/paste-roots');
   return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','paste-roots'],{
    cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8'
   }));
  },
 });
 editor.updateSelection(['image/a','image/b','toggle button/owner'],'image/a');
 assert.equal(editor.copyAsset(),true);
 doc.assets.ui.image.a.px=400;
 delete doc.assets.ui.image.source_only;
 doc.asset_order=doc.asset_order.filter(reference=>reference!==ref('source_only'));
 assert.equal(await editor.pasteAsset(),true);
 assert.equal(history.length,1);
 assert.deepEqual(Array.from(doc.asset_order).slice(-3),[ref('a_2'),ref('b_2'),ref('owner_2','toggle button')]);
 assert.deepEqual([doc.assets.ui.image.a_2.px,doc.assets.ui.image.a_2.py],[44,2]);
 assert.equal(doc.assets.ui.image.a.px,400);
 assert.deepEqual(Array.from(doc.assets.ui['toggle button'].owner_2.events,
  ({type,target})=>({type,target})),[show(ref('a_2'))]);
 assert.deepEqual(Object.keys(doc.scroll_groups),['zebra','alpha']);
 assert.equal(JSON.stringify(doc.scroll_groups.zebra.members),JSON.stringify([ref('a'),ref('a_2')]));
 assert.equal(JSON.stringify(doc.scroll_groups.alpha.members),JSON.stringify([ref('b'),ref('b_2')]));
});
test('exclusive tabs show existing roots once, with initial state and press switching',()=>{
 const doc=root({left:toggle(true,[show(ref('a')),show(ref('action','button'))],'tabs'),
 right:toggle(false,[show(ref('b')),show('animation.effect')],'tabs')});
 const before=JSON.stringify(doc),{editor,visible,click}=setup(doc);
 assert.ok(visible().includes(ref('a')));
 assert.ok(visible().includes(ref('action','button')));
 assert.ok(!visible().includes(ref('b')));
 assert.ok(!visible().includes('animation.effect'));
 assert.deepEqual(Array.from(editor.previewSnapshot().ordered,e=>e.ref),doc.asset_order);
 click('right');
 assert.ok(!visible().includes(ref('a')));
 assert.ok(!visible().includes(ref('action','button')));
 assert.ok(visible().includes(ref('b')));
 assert.ok(visible().includes('animation.effect'));
 click('right');assert.ok(visible().includes(ref('b')));
 click('left');assert.ok(visible().includes(ref('a')));
 assert.equal(JSON.stringify(doc),before);
});
test('shared assets use OR, existing hide overrides show, deleting last registration restores normal visibility',()=>{
 const doc=root({first:toggle(false,[show(ref('shared'))]),second:toggle(false,[show(ref('shared'))]),block:toggle(false,[hide(ref('shared'))])});
 const {visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('shared')));
 click('first');click('second');assert.equal(visible().filter(x=>x===ref('shared')).length,1);
 click('first');assert.ok(visible().includes(ref('shared')));
 click('block');assert.ok(!visible().includes(ref('shared')));
 click('block');assert.ok(visible().includes(ref('shared')));
 click('second');assert.ok(!visible().includes(ref('shared')));
 doc.assets.ui['toggle button'].first.events=[];
 doc.assets.ui['toggle button'].second.events=[];
 assert.ok(visible().includes(ref('shared')));
});
test('show gates respect nested owners, hide and scroll group visibility',()=>{
 const nested=toggle(true,[show(ref('shared'))]);
 const doc=root({left:toggle(true,[{type:'show',asset:{group:'toggle button',name:'nested',data:nested}}]),
 blocker:toggle(false,[hide(ref('left','toggle button'))]),
 viewport:toggle(false,[{type:'show_scroll_group',group:'list'}])});
 doc.scroll_groups={list:{px:0,py:0,width:100,height:100,scroll_x:false,scroll_y:true,members:[ref('left','toggle button')]}};
 const {visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('shared')));
 click('viewport');assert.ok(visible().includes(ref('shared')));
 click('blocker');assert.ok(!visible().includes(ref('shared')));
 click('blocker');assert.ok(visible().includes(ref('shared')));
 click('left');assert.ok(!visible().includes(ref('shared')));
});
test('conditional toggle chains and cycles resolve deterministically',()=>{
 const doc=root({start:toggle(false,[show(ref('one','toggle button'))]),
 one:toggle(true,[show(ref('two','toggle button')),show(ref('a'))]),
 two:toggle(true,[show(ref('one','toggle button')),show(ref('b'))])});
 const {visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('one','toggle button')));
 assert.ok(!visible().includes(ref('a')));
 click('start');assert.ok(visible().includes(ref('one','toggle button')));
 assert.ok(visible().includes(ref('two','toggle button')));
 assert.ok(visible().includes(ref('a'))&&visible().includes(ref('b')));
 click('start');assert.ok(!visible().includes(ref('a'))&&!visible().includes(ref('b')));
});
test('scroll visibility cycles need a reachable external toggle',()=>{
 const doc=root({
  root:toggle(false,[{type:'show_scroll_group',group:'first'}]),
  one:toggle(true,[{type:'show_scroll_group',group:'second'}]),
  two:toggle(true,[{type:'show_scroll_group',group:'first'}]),
 });
 doc.scroll_groups={first:{members:[ref('one','toggle button')]},second:{members:[ref('two','toggle button')]}};
 const {editor,click}=setup(doc);
 const groups=()=>Array.from(editor.previewState().visibleGroups);
 assert.deepEqual(groups(),[]);
 click('root');
 assert.deepEqual(groups(),['first','second']);
 click('root');
 assert.deepEqual(groups(),[]);
 const draft=structuredClone(doc);
 draft.assets.ui['toggle button'].root.events.push(hide(ref('root','toggle button')));
 const draftPreview=setup(draft);
 assert.deepEqual(Array.from(draftPreview.editor.previewState().visibleGroups),[]);
 draftPreview.click('root');
 assert.deepEqual(Array.from(draftPreview.editor.previewState().visibleGroups),[]);
});
test('rename/delete/remap update references in root and nested events, not embedded assets',()=>{
 const child=toggle(true,[show(ref('a')),hide(ref('b'))]);
 const doc=root({owner:toggle(true,[show(ref('a')),{type:'show',asset:{group:'toggle button',name:'child',data:child}}])});
 const {editor}=setup(doc);
 const owner=doc.assets.ui['toggle button'].owner;
 editor.rewriteAssetReferences(doc,x=>x===ref('a')?ref('renamed'):x);
 assert.equal(owner.events[0].target,ref('renamed'));
 assert.equal(child.events[0].target,ref('renamed'));
 assert.equal(doc.critical[0],ref('renamed'));
 editor.rewriteAssetReferences(doc,x=>x===ref('renamed')?null:x);
 assert.equal(owner.events.length,1);assert.equal(owner.events[0].asset.data,child);
 assert.equal(child.events.length,1);
 editor.rewriteTargetEvents([owner],x=>x===ref('b')?ref('copied'):x);
 assert.equal(child.events[0].target,ref('copied'));
});
test('asset rename applies shared reference slots without changing the edited source document',async()=>{
 const child=toggle(true,[show(ref('a'))]);
 const doc=root({owner:toggle(true,[show(ref('a')),{type:'show',asset:{group:'toggle button',name:'child',data:child}}])});
 doc.scroll_groups={list:{members:[ref('a'),ref('b')]}};
 const before=JSON.stringify(doc);
 const {editor}=setup(doc,{clone:structuredClone,api:async(path,request)=>{
  assert.equal(path,'/api/scene/rename-references');
  assert.equal(request.source,ref('a'));
  assert.equal(request.name,'renamed');
  assert.ok(request.assets.includes(ref('child','toggle button')));
  return [request.references.indexOf(ref('a'))];
 }});
 const next=await editor.renameDocument(doc,editor.readEntries(doc)[0],'renamed');
 assert.equal(JSON.stringify(doc),before);
 assert.equal(next.asset_order[0],ref('renamed'));
 assert.equal(next.critical[0],ref('renamed'));
 assert.equal(next.scroll_groups.list.members[0],ref('renamed'));
 assert.equal(next.assets.ui.image.renamed.file,doc.assets.ui.image.a.file);
 assert.equal(next.assets.ui['toggle button'].owner.events[0].target,ref('renamed'));
 assert.equal(next.assets.ui['toggle button'].owner.events[1].asset.data.events[0].target,ref('renamed'));
});
test('Widget timing uses its authored seconds per frame and includes the last frame',()=>{
 const samples=[[0.125,7],[1/240,0],[60,2],[0,0],[61,5]];
 const result=JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','animation-widget-timings'],
  {cwd:path.join(__dirname,'..'),input:JSON.stringify(samples),encoding:'utf8'}));
 assert.deepEqual(result,[[8,8],[1,240],[3,1/60],null,null]);
});

test('preview movement layouts use shared end-exclusive duration and stable authored key order',()=>{
 const samples=[[0,[[5.75,1,1]]],[-2,[[8.25,-1],[2]]],[0,[]],[3,[[9]]],[3.5,[[9]]]];
 const result=JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','animation-movement-layouts'],
  {cwd:path.join(__dirname,'..'),input:JSON.stringify(samples),encoding:'utf8'}));
 assert.deepEqual(result,[[6,[[1,2,0]]],[9,[[1,0],[0]]],[1,[]],[3,[[0]]],[null,[[0]]]]);
});

test('effect references distinguish missing values from malformed and unknown names',()=>{
 const references=[['omitted',{}],['valid',{se:'tap'}],['empty',{se:''}],
  ['unknown',{se:'Tap'}],['null',{se:null}]];
 const result=JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','effect-reference-issues'],
  {cwd:path.join(__dirname,'..'),input:JSON.stringify([['tap'],references]),encoding:'utf8'}));
 assert.deepEqual(result,['empty','unknown','null']);
});

test('audio registration edits use the typed scene bridge for background references',async()=>{
 const child={group:'button',name:'child',layer:1,critical:false,prefetch:false,data:{se:'tap'}};
 const doc={...root({owner:toggle(true,[{type:'show',asset:child}])}),version:2,scene:'home'};
 Object.assign(doc.assets,{bgm:{},se:{tap:{file:'./assets/tap.wav'}},background:{main:{button:{se:'tap'}}}});
 const {editor}=setup(doc,{clone:structuredClone,api:async(operation,request)=>{
  let command;
  if(operation==='/api/scene/rename-asset'){
   assert.equal(request.source,'se.tap');
   command='rename-scene-asset';
  }else{
   assert.equal(operation,'/api/scene/delete-assets');
   assert.deepEqual(Array.from(request.selected),['se.confirm']);
   command='delete-scene-assets';
  }
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--',command],{
   cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8',
  }));
 }});
 const renamed=await editor.editSceneAudioRegistration(doc,'se','tap','confirm');
 assert.equal(renamed.assets.background.main.button.se,'confirm');
 assert.equal(renamed.assets.ui['toggle button'].owner.events[0].asset.data.se,'confirm');
 assert.equal(doc.assets.background.main.button.se,'tap');
 const deleted=await editor.editSceneAudioRegistration(renamed,'se','confirm',null);
 assert.equal(deleted.assets.background.main.button.se,undefined);
 assert.equal(deleted.assets.ui['toggle button'].owner.events[0].asset.data.se,undefined);
 assert.deepEqual(Object.keys(deleted.assets.se),[]);
});
test('typed edits retain the source registry order used for later edits',async()=>{
 const doc=root({zebra:toggle(true,[],'tabs'),alpha:toggle(false,[],'tabs')},['b','a','c']);
 doc.version=2;doc.scene='edit_scene';
 doc.assets.bgm={zebra:{},alpha:{}};
 doc.assets.se={};doc.assets.background={};
 doc.scroll_groups={zebra:{},alpha:{}};
 const {editor}=setup(doc,{clone:structuredClone,api:async(path,request)=>{
  assert.equal(path,'/api/scene/rename-asset');
  const result=structuredClone(request.document);
  result.assets.ui.image={a:result.assets.ui.image.a,c:result.assets.ui.image.c,renamed:result.assets.ui.image.b};
  result.asset_order=result.asset_order.map(reference=>reference===request.source?ref(request.name):reference);
  result.assets.ui['toggle button']={alpha:doc.assets.ui['toggle button'].alpha,zebra:doc.assets.ui['toggle button'].zebra};
  result.assets.bgm={alpha:{},zebra:{}};
  result.scroll_groups={alpha:{},zebra:{}};
  return result;
 }});
 const next=await editor.renameDocument(doc,editor.readEntries(doc)[0],'renamed');
 assert.deepEqual(Object.keys(next.assets.ui.image),['renamed','a','c']);
 assert.equal(next.asset_order[0],ref('renamed'));
 assert.deepEqual(Object.keys(next.assets.ui['toggle button']),['zebra','alpha']);
 assert.deepEqual(Object.keys(next.assets.bgm),['zebra','alpha']);
 assert.deepEqual(Object.keys(next.scroll_groups),['zebra','alpha']);
 assert.deepEqual(Object.keys(doc.assets.ui.image),['b','a','c']);
});
test('deletion plan removes embedded assets, updates layers and keeps references to surviving duplicate names',async()=>{
 const popup={group:'image',name:'a',layer:0,data:image('popup')};
 const retained={group:'image',name:'retained',layer:2,data:image('retained')};
 const doc=root({owner:toggle(true,[{type:'show',asset:popup}]),
  other:toggle(true,[{type:'show',asset:retained},hide(ref('owner','toggle button')),show(ref('a'))])});
 doc.scroll_groups={list:{members:[ref('a'),ref('owner','toggle button')]}};
 const before=JSON.stringify(doc);
 const {editor}=setup(doc,{clone:structuredClone,api:async(path,request)=>{
  assert.equal(path,'/api/scene/delete-plan');
  const owner=request.entries.findIndex(entry=>entry[2]);
  assert.equal(request.entries[owner][0],ref('owner','toggle button'));
  const popup=request.entries.findIndex(entry=>entry[0]===ref('a')&&entry[1]===owner);
  assert.notEqual(popup,-1);
  return [[popup,owner],[owner]];
 }});
 const owner=editor.readEntries(doc).find(entry=>entry.name==='owner');
 const {next,removedKeys}=await editor.planDeletion(doc,[owner]);
 assert.equal(JSON.stringify(doc),before);
 assert.equal(removedKeys.size,2);
 assert.equal(next.assets.ui['toggle button'].owner,undefined);
 assert.equal(next.assets.ui['toggle button'].other.events[0].asset.layer,1);
 assert.equal(next.assets.ui['toggle button'].other.events.length,2);
 assert.equal(next.assets.ui['toggle button'].other.events[1].target,ref('a'));
 assert.equal(JSON.stringify(next.scroll_groups.list.members),JSON.stringify([ref('a')]));
 assert.equal(next.critical[0],ref('a'));
});
test('scroll group edits rewrite only matching root and embedded commands through SceneLogic',async()=>{
 const child={events:[{type:'hide_scroll_group',group:'old'},{type:'show_scroll_group',group:'keep'}]};
 const doc=root({owner:toggle(true,[{type:'show_scroll_group',group:'old'},
  {type:'show',asset:{group:'button',name:'child',data:child}},show(ref('a'))])});
 doc.assets.ui.button.action.events=[{type:'toggle_scroll_group',group:'old'}];
 const {editor}=setup(doc,{api:(operation,request)=>{
  assert.equal(operation,'/api/scene/scroll-event-plan');
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','scroll-event-plan'],{
   cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8'
  }));
 }});
 const owner=doc.assets.ui['toggle button'].owner;
 await editor.rewriteScrollEventReferences(doc,'old','new');
 assert.equal(owner.events[0].group,'new');
 assert.equal(child.events[0].group,'new');
 assert.equal(doc.assets.ui.button.action.events[0].group,'new');
 await editor.rewriteScrollEventReferences(doc,'new',null);
 assert.deepEqual(Array.from(owner.events,event=>event.type),['show','show_existing']);
 assert.deepEqual(Array.from(child.events,event=>event.group),['keep']);
 assert.equal(doc.assets.ui.button.action.events.length,0);
});
test('existing new-asset show and hide still use initial state, and embedded child is withdrawn',()=>{
 const doc=root({left:toggle(true,[hide(ref('a')),{type:'show',asset:{group:'image',name:'popup',layer:1,data:image('popup')}}],'tabs'),
 right:toggle(false,[],'tabs')});
 const {visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('a')));assert.ok(visible().includes(ref('popup')));
 click('right');assert.ok(visible().includes(ref('a')));assert.ok(!visible().includes(ref('popup')));
});
