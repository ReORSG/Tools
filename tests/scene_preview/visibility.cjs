'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {setup,show,hide,image,toggle,ref,root}=require('./fixture.cjs');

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
test('existing new-asset show and hide still use initial state, and embedded child is withdrawn',()=>{
 const doc=root({left:toggle(true,[hide(ref('a')),{type:'show',asset:{group:'image',name:'popup',layer:1,data:image('popup')}}],'tabs'),
 right:toggle(false,[],'tabs')});
 const {visible,click}=setup(doc);
 assert.ok(!visible().includes(ref('a')));assert.ok(visible().includes(ref('popup')));
 click('right');assert.ok(visible().includes(ref('a')));assert.ok(!visible().includes(ref('popup')));
});
