'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const vm=require('node:vm');
const {wasm}=require('../scene_artifacts.cjs');
const {runtimeSource,setup,image,toggle,ref,root}=require('./fixture.cjs');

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
