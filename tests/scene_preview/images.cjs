'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {setup,image,root}=require('./fixture.cjs');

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
