'use strict';
// Exercise the actual editor's private grouping/preview functions without a browser.
const assert=require('node:assert/strict');
const {test}=require('node:test');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const source=fs.readFileSync(path.join(__dirname,'../web/scene_editor.js'),'utf8');
const marker='return {render,reset,readEntries,';
assert.ok(source.includes(marker));
const instrumented=source.replace(marker,
 'return {configureToggleGroup,syncTogglePreviewConfig,switchPreviewToggle,toggleIsOn,normalized,render,reset,readEntries,');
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
 const context=vm.createContext({state:{doc:{data:doc}},requestAnimationFrame:()=>{},window:{addEventListener:()=>{}},document:{addEventListener:()=>{}}});
 vm.runInContext(instrumented,context);
 const editor=vm.runInContext('SceneStudio',context);
 // Preview sound is irrelevant to group state; use silent test entries on click.
 const click=name=>{const e=editor.normalized().find(e=>e.name===name&&e.group==='toggle button');editor.switchPreviewToggle({...e,item:{...e.item,se:undefined}});};
 const isOn=name=>editor.toggleIsOn(editor.normalized().find(e=>e.name===name&&e.group==='toggle button'));
 return {doc,context,editor,items:doc.assets.ui['toggle button'],click,isOn};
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
test('group existing independent toggles, preserve all non-group data and one ON',()=>{
 const {doc,editor,items,click,isOn}=setup();
 const before=withoutGrouping(doc);
 editor.configureToggleGroup(doc,['a','b'],'tabs','b');
 assert.equal(items.a.group,'tabs');assert.equal(items.a.default,'off');assert.equal(items.b.default,'on');
 assert.deepEqual(withoutGrouping(doc),before);checkGroups(items);
 assert.equal(isOn('a'),false);assert.equal(isOn('b'),true);
 click('a');assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
 click('a');assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
});
test('move members, repair source group and detach unchecked destination members',()=>{
 const {doc,editor,items}=setup();
 editor.configureToggleGroup(doc,['a','b','c'],'tabs','c');
 assert.equal(items.d.default,'on');assert.equal(items.e.default,'off');checkGroups(items);
 editor.configureToggleGroup(doc,['b','c','d'],'tabs','b');
 assert.equal(items.a.group,undefined);assert.equal(items.e.group,undefined);
 assert.equal(items.e.default,'off');assert.equal(items.f.group,'untouched');checkGroups(items);
 editor.configureToggleGroup(doc,['b','c'],'','');
 assert.equal(items.b.group,undefined);assert.equal(items.c.group,undefined);assert.equal(items.d.group,undefined);
 assert.equal(items.b.default,'on');assert.equal(items.f.default,'on');checkGroups(items);
});
test('invalid configuration is atomic',()=>{
 const {doc,editor}=setup();
 const before=JSON.stringify(doc);
 for(const [names,group,initial] of [[['a'],'tabs','a'],[['a','a'],'tabs','a'],[['a','b'],'tabs','c'],[['a','missing'],'tabs','a'],[['a','b'],'bad name','a'],[[],'','']]){
  assert.throws(()=>editor.configureToggleGroup(doc,names,group,initial));
  assert.equal(JSON.stringify(doc),before);
 }
});
test('preview resets affected groups on edits and undo/redo snapshots only',()=>{
 const {doc,context,editor,click,isOn}=setup();
 const before=structuredClone(doc);
 click('g');click('a');assert.equal(isOn('g'),true);assert.equal(isOn('a'),false);
 editor.configureToggleGroup(doc,['a','b'],'tabs','a');
 const after=structuredClone(doc);
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);assert.equal(isOn('g'),true);
 click('b');assert.equal(isOn('a'),false);assert.equal(isOn('b'),true);
 context.state.doc.data=before;
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),true);assert.equal(isOn('g'),true);
 context.state.doc.data=after;
 assert.equal(isOn('a'),true);assert.equal(isOn('b'),false);
 editor.configureToggleGroup(after,['a'],'','');
 click('a');assert.equal(isOn('a'),false);click('a');assert.equal(isOn('a'),true);
 assert.equal(after.assets.ui['toggle button'].b.group,undefined);
});
