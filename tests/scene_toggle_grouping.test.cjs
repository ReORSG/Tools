'use strict';
// Exercise the actual editor's private grouping/preview functions without a browser.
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
const source=fs.readFileSync(path.join(__dirname,'../web/scene/editor.js'),'utf8');
const marker='return {render,reset,readEntries,';
assert.ok(source.includes(marker));
const instrumented=source.replace(marker,
 'return {toggleChoices,uniqueAssetName,conversionLayers,configureToggleGroup,planToggleInitial,applyToggleGrouping,syncTogglePreviewConfig,switchPreviewToggle,toggleIsOn,normalized,render,reset,readEntries,');
const documentFor=()=>{
 const toggle=(defaultState,group)=>({default:defaultState,...(group?{group}:{}),
  px:12,py:25,state:{off:{file:'./assets/off.png'},on:{file:'./assets/on.png'}},
  events:[{type:'hide',target:'ui.image.test'}],se:'click'});
 return {assets:{ui:{'toggle button':{
  a:toggle('on'),b:toggle('on'),c:toggle('on','old'),d:toggle('off','old'),
  e:toggle('off','old'),f:toggle('on','untouched'),g:toggle('off','untouched')
 },image:{test:{file:'./assets/off.png'}}}},asset_order:['ui.toggle button.a'],
 critical:['ui.toggle button.a'],prefetch:['ui.toggle button.b']};
};
const setup=()=>{
 const doc=documentFor();
 const api=(operation,request)=>{
  const command={'/api/scene/configure-toggle-group':'configure-toggle-group','/api/scene/set-toggle-initial':'set-toggle-initial'}[operation];
  assert.ok(command);
  return JSON.parse(execFileSync('cargo',['run','--quiet','--offline','--locked','--',command],{
   cwd:path.join(__dirname,'..'),input:JSON.stringify(request),encoding:'utf8'
  }));
 };
 const context=vm.createContext({state:{doc:{data:doc}},TextEncoder,TextDecoder,requestAnimationFrame:()=>{},atob,
  window:{__SCENE_PREVIEW_WASM_B64__:wasm,addEventListener:()=>{}},document:{addEventListener:()=>{}},api});
 vm.runInContext(instrumented,context);
 const editor=vm.runInContext('SceneStudio',context);
 // Preview sound is irrelevant to group state; use silent test entries on click.
 const click=name=>{const e=editor.normalized().find(e=>e.name===name&&e.group==='toggle button');editor.switchPreviewToggle({...e,item:{...e.item,se:undefined}});};
 const isOn=name=>editor.toggleIsOn(editor.normalized().find(e=>e.name===name&&e.group==='toggle button'));
 const configure=async(target,...args)=>editor.applyToggleGrouping(target,await editor.configureToggleGroup(target,...args));
 return {doc,context,editor,items:doc.assets.ui['toggle button'],click,isOn,configure};
};
const checkGroups=items=>{
 const groups=new Map();
 for(const item of Object.values(items))if(item.group){if(!groups.has(item.group))groups.set(item.group,[]);groups.get(item.group).push(item);}
 for(const records of groups.values()){assert.ok(records.length>=2);assert.equal(records.filter(item=>item.default==='on').length,1);}
};
const withoutGrouping=doc=>{
 const result=structuredClone(doc);
 for(const item of Object.values(result.assets.ui['toggle button'])){delete item.group;delete item.default;}
 return result;
};
test('group existing independent toggles, preserve all non-group data and one ON',async()=>{
 const {doc,configure,items,click,isOn}=setup();
 const before=withoutGrouping(doc);
 await configure(doc,['a','b'],'tabs','b');
 assert.equal(items.a.group,'tabs');assert.equal(items.a.default,'off');assert.equal(items.b.default,'on');
 assert.deepEqual(withoutGrouping(doc),before);checkGroups(items);
 assert.equal(isOn('a'),false);assert.equal(isOn('b'),true);
 click('a');assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
 click('a');assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
});
test('move members, repair source group and detach unchecked destination members',async()=>{
 const {doc,configure,items}=setup();
 await configure(doc,['a','b','c'],'tabs','c');
 assert.equal(items.d.default,'on');assert.equal(items.e.default,'off');checkGroups(items);
 await configure(doc,['b','c','d'],'tabs','b');
 assert.equal(items.a.group,undefined);assert.equal(items.e.group,undefined);
 assert.equal(items.e.default,'off');assert.equal(items.f.group,'untouched');checkGroups(items);
 await configure(doc,['b','c'],'','');
 assert.equal(items.b.group,undefined);assert.equal(items.c.group,undefined);assert.equal(items.d.group,undefined);
 assert.equal(items.b.default,'on');assert.equal(items.f.default,'on');checkGroups(items);
});
test('repair follows editor registry order and leaves unrelated draft defaults untouched',async()=>{
 const {doc,configure}=setup();
 const items=doc.assets.ui['toggle button'];
 items.aa={...items.d};
 delete items.d;
 delete items.f.default;
 await configure(doc,['c'],'','');
 assert.equal(items.e.default,'on');
 assert.equal(items.aa.default,'off');
 assert.equal(items.f.default,undefined);
 assert.equal(items.f.group,'untouched');
});
test('invalid configuration is atomic',async()=>{
 const {doc,configure}=setup();
 const before=JSON.stringify(doc);
 for(const [names,group,initial] of [[['a'],'tabs','a'],[['a','a'],'tabs','a'],[['a','b'],'tabs','c'],[['a','missing'],'tabs','a'],[['a','b'],'bad name','a'],[[],'','']]){
  await assert.rejects(configure(doc,names,group,initial));
  assert.equal(JSON.stringify(doc),before);
 }
});
test('inspector initial selection changes only the requested group or independent toggle',async()=>{
 const {doc,editor,items}=setup();
 const before=withoutGrouping(doc);
 const select=async(name,next)=>editor.applyToggleGrouping(doc,await editor.planToggleInitial(doc,name,next));
 await select('e','on');
 assert.equal(items.c.default,'off');assert.equal(items.d.default,'off');assert.equal(items.e.default,'on');
 assert.equal(items.f.default,'on');assert.equal(items.a.default,'on');
 const selected=JSON.stringify(doc);
 await assert.rejects(select('e','off'));
 assert.equal(JSON.stringify(doc),selected);
 await select('d','off');assert.equal(JSON.stringify(doc),selected);
 await select('a','off');assert.equal(items.a.default,'off');assert.equal(items.b.default,'on');
 assert.deepEqual(withoutGrouping(doc),before);checkGroups(items);
});
test('preview resets affected groups on edits and undo/redo snapshots only',async()=>{
 const {doc,context,configure,click,isOn}=setup();
 const before=structuredClone(doc);
 click('g');click('a');assert.equal(isOn('g'),true);assert.equal(isOn('a'),false);
 await configure(doc,['a','b'],'tabs','a');
 const after=structuredClone(doc);
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);assert.equal(isOn('g'),true);
 click('b');assert.equal(isOn('a'),false);assert.equal(isOn('b'),true);
 context.state.doc.data=before;
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),true);assert.equal(isOn('g'),true);
 context.state.doc.data=after;
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
 await configure(after,['a'],'','');
 click('a');assert.equal(isOn('a'),false);click('a');assert.equal(isOn('a'),true);
 assert.equal(after.assets.ui['toggle button'].b.group,undefined);
});

test('registry plans preserve insertion order, exclusions and conversion conflicts',()=>{
 const {doc,editor,items}=setup();
 items.z={group:'late'};
 items.aa={group:'late'};
 const choices=editor.toggleChoices(doc,['ui.toggle button.c']);
 assert.equal(choices.old,'d');
 assert.equal(choices.late,'z');
 assert.deepEqual(Object.keys(editor.toggleChoices(doc,[],'late')),['late']);
 assert.equal(editor.uniqueAssetName('toggle button'),'new_toggle_button');
 items.new_toggle_button={};
 items.new_toggle_button_3={};
 assert.equal(editor.uniqueAssetName('toggle button'),'new_toggle_button_2');
 const entry={group:'button',key:'button/test',name:'test'};
 assert.equal(editor.conversionLayers(entry,'image',doc).conflict,true);
 assert.equal(editor.conversionLayers(entry,'window',doc).conflict,false);
});
