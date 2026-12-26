'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const path=require('node:path');
const {sceneCommand}=require('../scene_artifacts.cjs');
const {setup,show,hide,image,toggle,ref,root}=require('./fixture.cjs');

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
  return sceneCommand('reorder-roots',request);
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
  return sceneCommand('duplicate-root',request);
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
   return sceneCommand('paste-roots',request);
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
  return sceneCommand('scroll-event-plan',request);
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
