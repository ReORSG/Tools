'use strict';
const assert=require('node:assert/strict');
const {execFileSync}=require('node:child_process');
const {test}=require('node:test');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');

const root=path.join(__dirname,'..');
const artifacts=execFileSync('cargo',['build','--offline','--locked','--release',
 '--target','wasm32-unknown-unknown','--bin','scene-preview-clock','--message-format=json'],
 {cwd:root,encoding:'utf8'}).trim().split(/\r?\n/).map(line=>JSON.parse(line));
const wasm=fs.readFileSync(artifacts.find(entry=>entry.executable).executable).toString('base64');
const source=require('./scene_runtime.cjs');
const marker='return {render,reset,readEntries,';
assert.ok(source.includes(marker));

test('text raster jobs retain the concurrency and pixel limits across pruning',async()=>{
 const context=vm.createContext({Image:class{async decode(){}}});
 vm.runInContext(fs.readFileSync(path.join(root,'web/scene/text/raster_cache.js'),'utf8'),context);
 const requests=[];
 const cache=context.createSceneTextRasterCache(
  label=>new Promise(resolve=>requests.push({label,resolve})),
  ()=>{}
 );
 const label={text:'sample',font:'test.ttf',font_size:24,color:'#FFFFFFFF',offset_x:80,offset_y:5};
 const first=cache.get('one',label), second=cache.get('two',label), third=cache.get('three',label);
 const queued=cache.get('queued',label);
 assert.equal(cache.get('one',label),first);
 assert.equal(requests.length,3);
 assert.equal(requests[0].label.offset_x,0);
 cache.prune(new Set(['two','three']));
 assert.equal((await queued.promise).status,'cancelled');
 requests[0].resolve({width:1,height:1,image:'ignored'});
 requests[1].resolve({width:8192,height:8192,image:'first raster'});
 await first.promise;
 await second.promise;
 assert.equal(first.status,'cancelled');
 assert.equal(second.status,'ready');
 requests[2].resolve({width:1,height:1,image:'over budget'});
 assert.equal((await third.promise).status,'error');
 cache.reset();
 assert.deepEqual(Array.from(cache.entries()),[]);
});

test('toggle appearance validation rejects extra image states',()=>{
 const reference='ui.toggle button.menu';
 const image={file:'./assets/menu.png',uv:{u0:0,v0:0,u1:1,v1:1}};
 const records=[[reference,{state:{off:image,on:image}}],
  [reference,{state:{off:image,on:image,extra:image}}]];
 const results=JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','toggle-appearance-issues'],
  {cwd:root,input:JSON.stringify(records),encoding:'utf8'}));
 assert.deepEqual(results,[[reference,'Field("state")']]);
});

test('Scene load diagnostics keep valid required resources beside invalid registrations',()=>{
 const panel='ui.image.panel';
 const document={version:2,scene:'home',asset_order:[panel],critical:[panel,'background.main'],prefetch:[],
  assets:{bgm:{bad:{file:'./assets/bad.wav'},valid:{file:'./assets/valid.hca'}},
   se:{tap:{file:'./assets/tap.hca'}},background:{main:{file:'./assets/back.png',button:{se:'tap'}}},animation:{},
   ui:{image:{panel:{file:'./assets/panel.png'}},button:{},window:{},'toggle button':{}}}};
 const diagnostics=JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','scene-load-checks'],
  {cwd:root,input:JSON.stringify(document),encoding:'utf8'}));
 assert.deepEqual(diagnostics.resources,[
  {path:'back.png',required:true,references:['background.main']},
  {path:'panel.png',required:true,references:[panel]},
  {path:'tap.hca',required:true,references:['background.main']},
 ]);
 assert.equal(diagnostics.dependency_issues.length,1);
 assert.match(diagnostics.dependency_issues[0],/Audio.*bgm.bad/);
});

test('text raster budget resumes between measurement batches and accepts the exact limit',()=>{
 const check=request=>JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--','text-raster-budget'],
  {cwd:root,input:JSON.stringify(request),encoding:'utf8'}));
 const full=[0,0,4096,4096];
 const start=check({reserved:0,bounds:[full,full,full]});
 assert.equal(start.reserved,50331648);
 assert.deepEqual(check({reserved:start.reserved,bounds:[[0,0,9000,1],full,[0,0,1,1]]}),
  {reserved:67108864,limit:67108864,invalid:[0],overflow:2});
});
const instrumented=source.replace(marker,
 'return {textLabelError,textRasterKey,buttonVisualActive,attachedTextCorners,attachedTextHit,drawAttachedTexts,drawImageEntry,entryCorners,localHit,drawBackdrop,drawCanvas,planVisualConversion,applyScroll,clock,previewSnapshot,normalized,switchPreviewToggle,setRasterMocks:(image,text)=>{imageFor=image;textRasterFor=text;},render,reset,readEntries,');
const label=(overrides={})=>({text:'開始',font:'./assets/font/ui.ttf',font_size:24,color:'#FF9933DD',offset_x:10,offset_y:20,...overrides});
const data=(overrides={})=>({px:100,py:-50,sx:2,sy:3,rotate:Math.PI/2,flip_x:true,texts:[label()],file:'./assets/ui.png',...overrides});
const raster={status:'ready',width:40,height:10,image:'text-raster'};
const sprite={status:'ready',width:60,height:40,image:'parent-raster'};
const setup=(doc={assets:{ui:{image:{item:data()}}}},globals={})=>{
 const context=vm.createContext({state:{doc:{data:doc}},TextEncoder,TextDecoder,requestAnimationFrame:()=>{},
  window:{__SCENE_PREVIEW_WASM_B64__:wasm,addEventListener:()=>{}},atob,
  document:{addEventListener:()=>{}},clone:structuredClone,...globals});
 vm.runInContext(instrumented,context);
 const editor=vm.runInContext('SceneStudio',context);
 editor.setRasterMocks(()=>sprite,()=>raster);
 return editor;
};
const close=(a,b)=>assert.ok(Math.abs(a-b)<1e-8,`${a} != ${b}`);

test('local text anchor follows parent rotation, scale and flip without mirroring glyphs',()=>{
 const editor=setup(),entry={group:'image',item:data()};
 const points=editor.attachedTextCorners(entry);
 const xs=points.map(p=>p[0]),ys=points.map(p=>p[1]);
 close(Math.min(...xs),665);close(Math.max(...xs),695);
 close(Math.min(...ys),390);close(Math.max(...ys),470);
 assert.ok(editor.attachedTextHit(entry,{x:680,y:430}));
 assert.ok(!editor.attachedTextHit(entry,{x:710,y:430}));
 const calls=[],ctx={save:()=>calls.push(['save']),restore:()=>calls.push(['restore']),
  transform:(...args)=>calls.push(['transform',...args]),
  drawImage:(...args)=>calls.push(['drawImage',...args])};
 editor.drawAttachedTexts(ctx,entry);
 assert.deepEqual(calls.map(c=>c[0]),['save','transform','drawImage','restore']);
 calls[1].slice(1).forEach((value,index)=>close(value,[0,-2,3,0,680,430][index]));
 assert.deepEqual(calls[2],['drawImage','text-raster',-20,-5,40,10]);
});

test('normal button press scales parent and attached text together; slices retain text size',()=>{
 const editor=setup(),calls=[];
 const ctx=Object.fromEntries(['save','restore','translate','rotate','scale','transform','drawImage'].map(name=>[name,(...args)=>calls.push([name,...args])]));
 const entry={group:'button',item:data({sx:1.5,sy:2,rotate:0,flip_x:false,press_scale:.8,
  state:{idle:{file:'./assets/ui.png'},'on push':{file:'./assets/ui.png'}}})};
 assert.equal(editor.buttonVisualActive(entry,true),false);
 assert.equal(editor.buttonVisualActive({group:'button',item:data()},true),true);
 editor.drawImageEntry(ctx,entry,true);
 const matrices=calls.filter(c=>c[0]==='transform');
 matrices[0].slice(1).forEach((value,index)=>close(value,[1.2,0,0,1.6,740,410][index]));
 matrices[1].slice(1).forEach((value,index)=>close(value,[1.2,0,0,1.6,752,378][index]));
 assert.deepEqual(calls.find(c=>c[0]==='drawImage'&&c[1]==='text-raster'),['drawImage','text-raster',-20,-5,40,10]);
 assert.ok(editor.localHit(entry,{x:782,y:410},sprite));
 const sliced={group:'window',item:data({sx:5,sy:6,rotate:0,flip_x:false})};
 const points=editor.attachedTextCorners(sliced);
 close(Math.max(...points.map(p=>p[0]))-Math.min(...points.map(p=>p[0])),40);
 close(Math.max(...points.map(p=>p[1]))-Math.min(...points.map(p=>p[1])),10);
});

test('shared geometry projects rotated sprites and backdrop crops',()=>{
 const editor=setup(),entry={group:'image',item:data()};
 const points=editor.entryCorners(entry,sprite);
 close(Math.min(...points.map(point=>point[0])),680);
 close(Math.max(...points.map(point=>point[0])),800);
 assert.equal(editor.localHit(entry,{x:815,y:410},sprite),false);
 assert.equal(editor.localHit(entry,{x:785,y:410},sprite),true);
 assert.equal(editor.localHit({group:'image',item:data({sx:0})},{x:740,y:410},sprite),false);
 const calls=[];
 editor.drawBackdrop({drawImage:(...args)=>calls.push(args)},{assets:{background:{main:data()}}});
 assert.equal(calls.length,1);
 const [,x,y,width,height,...destination]=calls[0];
 close(x,0);close(y,3.125);close(width,60);close(height,33.75);
 assert.deepEqual(destination,[0,0,1280,720]);
});

test('label appearance cache ignores offset; text validation handles RGBA, font path and limits',()=>{
 const editor=setup();
 assert.equal(editor.textLabelError(label()),'');
 assert.equal(editor.textRasterKey(label()),editor.textRasterKey(label({offset_x:200,offset_y:-300})));
 assert.equal(editor.textRasterKey(label()),editor.textRasterKey(label({color:'#ff9933dd'})));
 assert.equal(editor.textRasterKey(label({color:'#ffffff'})),null);
 assert.notEqual(editor.textRasterKey(label()),editor.textRasterKey(label({font_size:25})));
 const appearances=[label(),label({offset_x:200,color:'#ff9933dd'}),label({font_size:25})];
 const styles=JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','validate-text-labels'],
  {cwd:root,input:JSON.stringify(appearances),encoding:'utf8'}));
 assert.deepEqual(styles.map(style=>JSON.stringify(style.raster_key)),appearances.map(editor.textRasterKey));
 assert.equal(editor.textLabelError(label({text:'日本語\n😀'})),'');
 for(const bad of [{text:''},{text:'   '},{text:'x\t'},{text:'\uD800'},{color:'#112233'},{font:'./assets/../out/font.ttf'},
  {font:'C:/test.ttf'},{font_size:0},{offset_y:Infinity},{offset_x:null}])assert.ok(editor.textLabelError(label(bad)));
});

test('kind conversion keeps attached labels, updates references and removes owned children',async()=>{
 const image=data();
 const doc={version:2,scene:'home',assets:{ui:{image:{item:image}}},
  asset_order:['ui.image.item'],critical:['ui.image.item'],prefetch:[],
  scroll_groups:{list:{members:['ui.image.item']}}};
 const {planVisualConversion}=setup(doc,{api:(route,request)=>{
  assert.equal(route,'/api/scene/convert-root');
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--','convert-root'],
   {cwd:root,input:JSON.stringify(request),encoding:'utf8'}));
 }});
 const toToggle=await planVisualConversion(doc,{group:'image',ref:'ui.image.item'},'toggle button');
 const converted=toToggle.assets.ui['toggle button'].item;
 assert.deepEqual(converted.texts,image.texts);
 assert.equal(toToggle.assets.ui.image.item,undefined);
 assert.deepEqual(toToggle.critical,['ui.toggle button.item']);
 assert.deepEqual(toToggle.scroll_groups.list.members,['ui.toggle button.item']);
 converted.events=[{type:'show',asset:{group:'image',name:'child',layer:0,critical:false,prefetch:false,data:image}}];
 const back=await planVisualConversion(toToggle,
  {name:'item',group:'toggle button',ref:'ui.toggle button.item',item:converted},'image','on');
 assert.deepEqual(back.assets.ui.image.item.texts,image.texts);
 assert.deepEqual(back.asset_order,['ui.image.item']);
 assert.equal(back.assets.ui.image.item.events,undefined);
 assert.deepEqual(doc.asset_order,['ui.image.item']);
});

test('window conversion uses cropped source dimensions and preserves scene references',async()=>{
 const image=data({sx:1,sy:1,uv:{u0:0,v0:0,u1:.5,v1:1}});
 const native=(op,request)=>JSON.parse(execFileSync('cargo',
  ['run','--quiet','--offline','--locked','--',op],
  {cwd:root,input:JSON.stringify(request),encoding:'utf8'}));
 const texture=[100,2];
 const defaults=native('window-conversion-defaults',{entry:image,texture});
 assert.deepEqual(defaults,{size:{width:50,height:2},slice:{left:10,right:10,top:0,bottom:0},
  slice_mode:'horizontal'});
 const doc={version:2,scene:'home',assets:{ui:{image:{item:image}}},
  asset_order:['ui.image.item'],critical:['ui.image.item'],prefetch:[]};
 const {planVisualConversion}=setup(doc,{api:(route,request)=>{
  assert.equal(route,'/api/scene/convert-root');
  return native('convert-root',{...request,texture,max_side:8192,max_pixels:16777216});
 }});
 const candidate={...image,...defaults,fill:'stretch',alpha:'source'};
 const plan=await planVisualConversion(doc,{group:'image',ref:'ui.image.item'},'window',null,candidate);
 assert.deepEqual(plan.asset_order,['ui.window.item']);
 assert.deepEqual(plan.critical,['ui.window.item']);
 assert.deepEqual(plan.assets.ui.window.item,candidate);
 assert.equal(plan.assets.ui.image.item,undefined);
});

test('scroll extent includes labels outside the image; conditional parent follows toggle state',()=>{
 const record=data({px:0,py:0,sx:1,sy:1,rotate:0,flip_x:false,texts:[label({offset_x:200,offset_y:0})]});
 const doc={assets:{ui:{image:{item:record},'toggle button':{owner:{default:'off',events:[{type:'show_existing',target:'ui.image.item'}]}}}},
  scroll_groups:{list:{px:0,py:0,width:100,height:100,scroll_x:true,scroll_y:false,members:['ui.image.item']}}};
 const clips=[];
 const draws=[];
 const ctx={save(){},restore(){},clearRect(){},fillRect(){},transform(){},
  beginPath(){},rect:(...bounds)=>clips.push(bounds),clip(){draws.push('clip');},
  drawImage(image){draws.push(image);}};
 const canvas={getContext:()=>ctx};
 const editor=setup(doc,{document:{addEventListener(){},getElementById:id=>id==='scene-preview'?canvas:null}});
 assert.equal(editor.scrollLimits('list').x[0],-170);
 for(let step=0;step<2;step++){
  assert.equal(editor.clock().scroll_wheel(1000,0,0,0,1),1);
  editor.applyScroll('list');
 }
 assert.equal(editor.previewState().scroll.list.x,-170);
 assert.equal(editor.previewState().scroll.list.y,0);
 assert.ok(!Array.from(editor.previewSnapshot().entries,e=>e.ref).includes('ui.image.item'));
 editor.switchPreviewToggle(editor.normalized().find(e=>e.name==='owner'));
 assert.ok(Array.from(editor.previewSnapshot().entries,e=>e.ref).includes('ui.image.item'));
 editor.drawCanvas('preview',false);
 assert.deepEqual(clips,[[590,310,100,100]]);
 const clipIndex=draws.indexOf('clip');
 assert.ok(clipIndex>=0);
 assert.deepEqual(draws.slice(clipIndex,clipIndex+3),['clip','parent-raster','text-raster']);
});
