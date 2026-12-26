'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {setup,ref,root}=require('./fixture.cjs');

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
