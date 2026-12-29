'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const {context,runEditor}=require('./fixture.cjs');

test('generator accepts padded enemy IDs and rejects syntax before overflow or duplicates',()=>{
 const ids=(text,toggle)=>Array.from(context.toolsPreview('quest.editor_enemy_ids',{text,toggle}));
 assert.deepEqual(ids('0001\uFEFF, 0,4294967295'),[1,0,4294967295]);
 assert.deepEqual(ids('1,2,3',2),[1,3]);
 assert.deepEqual(ids('',0),[0]);
 assert.throws(()=>ids('4294967296,\u00851'),/\u30ab\u30f3\u30de/);
 assert.throws(()=>ids('1,01,4294967296'),/\u7bc4\u56f2/);
 assert.throws(()=>ids('1,01'),/\u91cd\u8907/);
});

test('Quest rewards validate row syntax before checking the item master',()=>{
 const rewards=context.toolsPreview('quest.editor_rewards',{rows:[['1','2'],['1','3']]});
 assert.deepEqual(Array.from(rewards,row=>row.count),[2,3]);
 assert.throws(()=>context.toolsPreview('quest.editor_rewards',{rows:[['01','2']]}),/Item ID/);
 const checked=context.toolsPreview('quest.editor_rewards',{rows:[['1','2'],['1','3']],item_ids:['1']});
 assert.deepEqual(Array.from(checked,row=>row.count),[2,3]);
 assert.deepEqual(Array.from(context.toolsPreview('quest.editor_rewards',{rows:[],item_ids:[]})),[]);
 assert.throws(()=>context.toolsPreview('quest.editor_rewards',{rows:[['1','2']],item_ids:[]}),/Offline Item Master/);
 assert.throws(()=>context.toolsPreview('quest.editor_rewards',{rows:[['1','2'],['01','3']],item_ids:[]}),/Item ID/);
});

test('Quest generation gates preview, confirmation, conflicting writes and opening after save',()=>{
 const editor=vm.createContext({toolsPreview:context.toolsPreview});
 runEditor(editor,'quest/generator.js');
 const action=editor.questGenerationAction;
 const submit={stage:'submit',output:'editor',count:1,confirmed:true,dirty:true,
  current:'out/quest/1.json',paths:['out/quest/2.json','out/quest/1.json']};
 assert.throws(()=>action({...submit,count:2,confirmed:false}),/生成結果を確認/);
 for(const stage of ['preview','submit']){
  assert.throws(()=>action({...submit,stage,count:2}),/1件のみ/);
 }
 assert.equal(action({stage:'preview',output:'files',count:2}),'preview');
 assert.equal(action(submit),'confirm_replace');
 assert.equal(action({...submit,dirty:false}),'replace');
 const files={...submit,output:'files',count:2};
 assert.throws(()=>action(files),/保存先IDが重複/);
 assert.equal(action({...files,current:'out/quest/3.json'}),'create');
 assert.equal(action({...files,dirty:false}),'create');
 assert.equal(action({stage:'created',dirty:false,count:1}),'open');
 assert.equal(action({stage:'created',dirty:true,count:1}),'keep');
 assert.equal(action({stage:'created',dirty:false,count:2}),'keep');
});

const fields=['attribute','hp','attack','defense','speed','skill1','skill2','gold','objecttype','animationeffect'];

test('Quest status batches preserve missing-field order and browser whitespace',()=>{
 const statuses=[null,{},{
  attribute:0,hp:'\uFEFF',attack:'\u0085',defense:' 2',speed:0,skill1:'',
  skill2:'0',gold:null,objecttype:0,animationeffect:false
 }];
 const expected=statuses.map(status=>fields.filter(key=>{
  const value=status?.[key];
  return value==null||(typeof value==='string'&&!value.trim());
 }));
 const actual=context.toolsPreview('quest.editor_missing_status_fields',{statuses});
 assert.deepEqual(Array.from(actual,fields=>Array.from(fields)),expected);
 const index=context.toolsPreview('quest.editor_status_index',{document:{
  enemy_status:{1:statuses[2],2:null},
  wave1:{placement:{mode:'fixed',slots:{1:{id:3}}}}
 }});
 assert.deepEqual(Array.from(index.references),['3']);
 assert.equal(index.missing['1'],expected[2].length);
 assert.equal(index.missing['2'],fields.length);
});

test('Quest status edits flag duplicate skills and focus the first invalid field',()=>{
 const calls=[];
 const editor=vm.createContext({toolsPreview(op,input){
  calls.push(op);
  return context.toolsPreview(op,input);
 }});
 runEditor(editor,'quest/status.js');
 let focused;
 const nodes=Object.fromEntries(fields.map(key=>['#quest-status-'+key,{value:'0',focus(){focused=key}}]));
 const host={querySelector:selector=>nodes[selector]};
 const read=()=>editor.readQuestStatusEdit(host,{skill1:'42',skill2:'17'},{skill1:'42',skill2:'17'});
 nodes['#quest-status-skill1'].value='42';
 nodes['#quest-status-skill2'].value='42';
 const result=read();
 assert.deepEqual(calls,['quest.editor_status_edit']);
 assert.equal(result.updated.skill1,'42');
 assert.equal(result.updated.skill2,42);
 assert.equal(result.duplicate,true);
 nodes['#quest-status-skill1'].value='0';
 nodes['#quest-status-skill2'].value='0';
 assert.equal(read().duplicate,false);
 nodes['#quest-status-hp'].value='';
 nodes['#quest-status-skill2'].value='\ud800';
 assert.throws(read,/HP: Required value missing/);
 assert.equal(focused,'hp');
 nodes['#quest-status-hp'].value='1';
 assert.throws(read);
 assert.equal(focused,'skill2');
 nodes['#quest-status-skill2'].value='12';
 assert.equal(editor.readQuestStatusEdit(host,{skill2:'\ud800'},{skill2:'\ud800'}).updated.skill2,12);
});

test('Quest metadata edits preserve placement order and validate before any changes',()=>{
 const data={enemy_status:{1:{}},
  wave2:{placement:{mode:'fixed',slots:{3:{id:1}}}},
  wave01:{placement:{mode:'auto',candidates:[{id:2}]}},
  wave1:{placement:{mode:'auto',candidates:[{id:3}]}},
  wave3:{placement:{mode:'draft',candidates:[{id:4}]}}};
 const calls=[];
 let save,focused,changes=0;
 const editor=vm.createContext({state:{doc:{data}},esc:String,renderQuest(){},
  toolsPreview(op,input){calls.push(op);return context.toolsPreview(op,input)},
  modal(title,html,apply){save=apply;assert.equal(html.match(/data-meta-field=/g).length,5)},
  changeDoc(change){changes++;change(data)}
 });
 runEditor(editor,'quest/status.js','quest/placement/metadata.js');
 editor.openQuestMetadata();
 const nodes=['1','-2','2','3',''].map((value,i)=>({value,dataset:{metaField:String(i)},focus(){focused=i}}));
 const host={querySelectorAll:()=>nodes};
 assert.equal(save(host),true);
 assert.deepEqual(calls,['quest.editor_metadata_placements','quest.editor_metadata_values']);
 assert.deepEqual(data.enemy_status[1],{objecttype:1,animationeffect:-2});
 assert.equal(data.wave2.placement.slots[3].bosstype,2);
 assert.equal(data.wave1.placement.candidates[0].bosstype,3);
 assert.equal(data.wave3.placement.candidates[0].bosstype,0);
 assert.equal(data.wave01.placement.candidates[0].bosstype,undefined);
 nodes[0].value='0';
 nodes[2].value='4';
 assert.throws(()=>save(host),/bosstype: Integer value out of range/);
 assert.equal(focused,2);
 assert.equal(changes,1);
 assert.equal(data.enemy_status[1].objecttype,1);
 editor.state.doc={data};
 assert.throws(()=>save(host),/Questが切り替わりました/);
 assert.equal(changes,1);
});

test('extra slots distinguish the selected owner and report conflicting partial drafts',()=>{
 const rows=context.toolsPreview('quest.editor_multi_rows',{selected:2,multi:[3,'4'],others:[[1,[3]]]});
 assert.equal(rows.length,9);
 assert.equal(rows[0].occupied,true);
 assert.equal(rows[1].disabled,true);
 assert.equal(rows[1].occupied,false);
 assert.equal(rows[2].checked,true);
 assert.equal(rows[2].occupied,true);
 assert.equal(rows[3].checked,false);
 const toggle=(multi,slot,checked)=>Array.from(context.toolsPreview('quest.editor_multi_toggle',{multi,slot,checked}));
 assert.deepEqual(toggle([4,3,3],2,true),[2,3,4]);
 assert.deepEqual(toggle([3,4,3],3,false),[4]);
});

test('Quest wave view preserves selection and placement across editor drafts',()=>{
 const fixed={placement:{mode:'fixed',slots:{1:{id:8,multi:[3]},3:{id:9},8:null}}};
 const auto={placement:{mode:'auto',candidates:[{id:10}]}};
 const document={wave10:auto,wave02:fixed,wave3:null,clear_rewards:[]};
 const view=(selected,doc=document)=>context.toolsPreview('quest.editor_wave_view',{document:doc,selected});
 const fallback=view('missing');
 assert.deepEqual(Array.from(fallback.waves),['wave02','wave3','wave10']);
 assert.equal(fallback.selected,'wave02');
 assert.equal(fallback.occupied[3],'1');
 assert.equal(fallback.occupied[8],undefined);
 assert.equal(fallback.enemies[3].id,9);
 assert.equal(fallback.can_move_up,false);
 assert.equal(fallback.can_move_down,true);
 const last=view('wave10');
 assert.equal(last.enemies[0].id,10);
 assert.equal(Object.keys(last.occupied).length,0);
 assert.equal(last.can_move_up,true);
 assert.equal(last.can_move_down,false);
 assert.equal(Object.keys(view('wave3').enemies).length,0);
 assert.equal(view(undefined,{}).selected,null);
});

test('Quest route import keeps identical existing mappings and rejects conflicting additions',()=>{
 const input={existing:[['saved',1]],buttons:['next','another'],quest_ids:[2,3]};
 const merge=imported=>context.toolsPreview('quest.editor_route_import_additions',{...input,imported});
 assert.equal(JSON.stringify(merge([['saved',1],['another',3],['next',2]])),'[["another",3],["next",2]]');
 assert.throws(()=>merge([['next',2],['saved',3]]),/既存の対応と競合しています: saved/);
 assert.throws(()=>merge([['missing',2]]),/参照候補がありません: missing → 2/);
 assert.throws(()=>merge([['next',4]]),/参照候補がありません: next → 4/);
 assert.equal(JSON.stringify(input.existing),'[["saved",1]]');
 const edit=(patch)=>context.toolsPreview('quest.editor_route_row',
  {key:'saved',text:'2',button_exists:true,existing:input.existing,edited_index:null,quest_ids:input.quest_ids,...patch});
 assert.equal(edit({edited_index:0}),2);
 assert.throws(()=>edit({}),/ボタンキーが登録済みです/);
 assert.throws(()=>edit({text:'02'}),/実在するQuest/);
 assert.throws(()=>edit({text:'1'}),/実在するQuest/);
 assert.throws(()=>edit({button_exists:false,text:'02'}),/一意なボタン名/);
});

test('Quest route status distinguishes missing buttons and missing quests',()=>{
 const status=context.toolsPreview('quest.editor_route_status',{
  rows:[['gone',4],['next',4],['another',3]],
  buttons:['next','another','unused'],quest_ids:[3]
 });
 assert.equal(status.unmapped,1);
 assert.deepEqual(Array.from(status.issues),['missing_button','missing_quest','resolved']);
});
