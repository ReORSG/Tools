'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');

const root=path.resolve(__dirname,'..');
const output=execFileSync('cargo',['build','--offline','--locked','--release',
 '--manifest-path','rust_core/Cargo.toml','--bin','tools-preview',
 '--target','wasm32-unknown-unknown','--message-format=json'],{cwd:root,encoding:'utf8'});
const artifact=output.trim().split(/\r?\n/).map(line=>JSON.parse(line)).find(event=>event.executable);
const window={__TOOLS_PREVIEW_WASM_B64__:fs.readFileSync(artifact.executable).toString('base64')};
const context=vm.createContext({window,TextEncoder,TextDecoder,atob});
vm.runInContext(fs.readFileSync(path.join(root,'web/runtime/wasm.js'),'utf8'),context);

test('search preserves row identity and order across WASM batches and subsequent commands',()=>{
 const rows=Array.from({length:8300},(_,i)=>({name:'Entry '+i}));
 const query='  409\uFEFFENTRY ';
 const found=context.searchRows(rows,query,row=>row.name);
 const expected=rows.filter(row=>row.name.includes('409'));
 assert.equal(found.length,expected.length);
 found.forEach((row,i)=>assert.equal(row,expected[i]));
 assert.equal(context.toolsPreview('character.editor_id',{id:' 001000 '}).base,1000);
 assert.equal(context.toolsPreview('character.editor_id',{id:'1e3'}),null);
 assert.equal(context.toolsPreview('quest.editor_route_id',{text:'0'}),0);
 assert.throws(()=>context.toolsPreview('quest.editor_route_id',{text:'4294967296'}));
 assert.equal(context.searchRows(rows,'ENTRY 8299',row=>row.name)[0],rows.at(-1));
});

test('WebView refuses a non-advancing module transfer before appending chunks',async()=>{
 context.api=async()=>({next:0,total:4,base64:'AAAA'});
 await assert.rejects(context.loadRuntimeModule('tools'),/transfer failed/);
});

test('motion edits validate draft values and repair marker indices in the same request',()=>{
 const sequence={id:'s',stages:['wait','wait'],stage_ids:['a','b'],wait_after_ticks:[3,0],
  movement_after:[{target:[1,2],speed_px_per_tick:4,start_on:'motion_end'},null]};
 const markers=[{when:{anchor:'stage_start',sequence_id:'s',stage_id:'a',stage_index:0},approved:true}];
 const edit=(field,value)=>context.toolsPreview('motion.preview_change',{sequence,markers,
  change:{index:0,field,value,number:value.trim()?Number(value):null}});
 assert.equal(edit('wait','').previous,3);
 assert.equal(edit('wait','9007199254740991').sequence.wait_after_ticks[0],Number.MAX_SAFE_INTEGER);
 assert.equal(edit('speed','0').previous,4);
 assert.equal(edit('target_x','-100000').sequence.movement_after[0].target[0],-100000);
 const result=edit('stage_id','b');
 assert.equal(result.markers[0].when.stage_index,1);
 assert.equal(result.markers[0].approved,false);
});

test('timeline batches marker ticks and refreshes after an in-place motion edit',()=>{
 const sequence={id:'s',start_tick:3,stages:['wait','attack'],stage_ids:['a','b'],wait_after_ticks:[2,0]};
 const markers=[{when:{stage_id:'b',anchor:'stage_start',offset_ticks:-1}},{when:{stage_id:'unknown'}}];
 const calls=[];
 const editor=vm.createContext({
  state:{motion:{sequence,markers}},
  toolsPreview(op,input){calls.push(op);return context.toolsPreview(op,input);},
 });
 vm.runInContext(fs.readFileSync(path.join(root,'web/motion/editor.js'),'utf8'),editor);
 editor.markMotionDirty=()=>{};
 const intervals=editor.calcMotionIntervals();
 assert.equal(editor.markerTick(markers[0]),28);
 assert.equal(editor.markerTick(markers[1]),0);
 assert.equal(editor.motionEnd(),53);
 assert.deepEqual(calls,['motion.preview_timeline']);
 editor.changeMotion((_s,rows)=>{rows[0].when.offset_ticks=2;},false);
 assert.equal(editor.markerTick(markers[0]),31);
 const marker=context.toolsPreview('motion.preview_new_marker',{
  intervals,tick:1,id:'m',kind:'reaction_motion',sequence_id:'s',
 });
 assert.equal(marker.when.stage_id,'a');
 assert.equal(marker.when.offset_ticks,-2);
 assert.equal(marker.settings.motion,'damage');
 assert.deepEqual(Array.from(context.toolsPreview('motion.preview_shift',{offsets:[0,3,-4,null,0.5],delta:-7})),[-7,-4,-11,-7,-7]);
});

test('motion clock matches fractional callbacks, seek limits and inclusive playback end',()=>{
 const core=context.toolsCore();
 for(const tick of [NaN,Infinity,-3,1.5,0,1,10,11,2**53]){
  const expected=Number.isSafeInteger(tick)?Math.max(0,Math.min(tick,10)):0;
  assert.equal(core.tools_motion_seek(tick,10),expected);
 }
 for(const width of [0,10,133.25]){
  for(const x of [-100,0,5,10,20,199]){
   const expected=Math.round(Math.max(0,Math.min(1,(x-5)/width))*53);
   assert.equal(core.tools_motion_track(x,5,width,53),expected);
  }
 }
 for(const times of [[0,10,50,50.5,100],[0,-1,2,11,22,88],[80,81,92,99,100,112,120,1500]]){
  let last=times[0],fraction=0,tick=0;
  core.tools_motion_begin(last);
  for(const now of times.slice(1)){
   fraction+=(now-last)*60/1000;last=now;
   const step=Math.floor(fraction);fraction-=step;
   const expected=!step?NaN:tick+step>3?-1:Math.max(0,tick+step);
   assert.equal(core.tools_motion_tick(now,tick,3),expected);
   if(expected===-1)break;
   if(step)tick=expected;
  }
 }
 let callback;
 const drawn=[],editor=vm.createContext({
  state:{motion:{markers:[]},motionTick:0},$:()=>null,performance:{now:()=>0},
  toolsCore:()=>core,requestAnimationFrame(fn){callback=fn;return 1;},
  cancelAnimationFrame(){callback=null;},
  MotionStage:{sample(tick){drawn.push(tick);return {};},draw(){}},
 });
 vm.runInContext(fs.readFileSync(path.join(root,'web/motion/editor.js'),'utf8'),editor);
 editor.$=id=>id==='#play-tick'?{}:null;
 editor.motionEnd=()=>3;
 editor.playMotion();
 callback(10);callback(50);callback(100);
 assert.deepEqual(drawn,[3,0]);
 assert.equal(callback,null);
 assert.equal(editor.state.motionPlaying,false);
});

test('motion stage resolves defender duration after the reaction marker chooses its motion',()=>{
 const state={motion:{preview_source:'a/b'},motionArmature:'A'};
 const stage=vm.createContext({state,toolsCore:context.toolsCore});
 const source=fs.readFileSync(path.join(root,'web/motion/stage.js'),'utf8');
 vm.runInContext(source.replace('return {draw,mount,sample};','return {frameRequest};'),stage);
 const request=vm.runInContext('MotionStage.frameRequest',stage);
 const frame={attacker:{motion:'swing',frame:8},reaction:{motion:'hit 2',frame:9}};
 assert.equal(request('attacker',frame),'/api/motion/preview?path=a%2Fb&armature=A&motion=swing&frame=8&width=480&height=360');
 assert.equal(request('defender',frame),null);
 state.motionDefenderSource='c/d';state.motionDefenderArmature='D';
 for(const duration of [undefined,0,1,5,10,30]){
  state.motionDefenderAsset={armatures:{D:{'hit 2':{duration}}}};
  const expected=Math.min((duration||1)-1,9);
  assert.equal(request('defender',frame),
   `/api/motion/preview?path=c%2Fd&armature=D&motion=hit%202&frame=${expected}&width=480&height=360`);
 }
});

test('generator accepts padded enemy IDs and rejects syntax before overflow or duplicates',()=>{
 const ids=(text,toggle)=>Array.from(context.toolsPreview('quest.editor_enemy_ids',{text,toggle}));
 assert.deepEqual(ids('0001\uFEFF, 0,4294967295'),[1,0,4294967295]);
 assert.deepEqual(ids('1,2,3',2),[1,3]);
 assert.deepEqual(ids('',0),[0]);
 assert.throws(()=>ids('4294967296,\u00851'),/\u30ab\u30f3\u30de/);
 assert.throws(()=>ids('1,01,4294967296'),/\u7bc4\u56f2/);
 assert.throws(()=>ids('1,01'),/\u91cd\u8907/);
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
 vm.runInContext(fs.readFileSync(path.join(root,'web/quest/generator.js'),'utf8'),editor);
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

test('Quest status batches preserve missing-field order and browser whitespace',()=>{
 const fields=['attribute','hp','attack','defense','speed','skill1','skill2','gold','objecttype','animationeffect'];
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

 const calls=[];
 const editor=vm.createContext({toolsPreview(op,input){
  calls.push(op);
  return context.toolsPreview(op,input);
 }});
 vm.runInContext(fs.readFileSync(path.join(root,'web/quest/status.js'),'utf8'),editor);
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
 for(const file of ['status','placement/metadata']){
  vm.runInContext(fs.readFileSync(path.join(root,'web/quest/'+file+'.js'),'utf8'),editor);
 }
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

test('Atlas selection keeps the first smallest frame and refreshes after a sheet switch',()=>{
 const frame=(x,size)=>({x,y:0,packed_width:size,packed_height:size});
 const sheet={frames:[frame(0,100),frame(10,20),frame(10,20)],image_size:[100,100]};
 const other={frames:[frame(10,20)],image_size:[100,100]};
 const pick=(atlas,x)=>context.atlasFrameAt(atlas,{left:7,top:1,width:50,height:50},{clientX:x,clientY:2});
 assert.equal(pick(sheet,12),sheet.frames[1]);
 assert.equal(pick(sheet,22),sheet.frames[0]);
 assert.equal(pick(other,22),undefined);
 assert.equal(pick(sheet,12),sheet.frames[1]);
 assert.equal(pick(sheet,57),undefined);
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

test('formation grid selection wins over capacity and removal selects the first remaining grid',()=>{
 const edit=(grids,grid,action='select')=>context.toolsPreview('formation.editor_grid',{grids,grid,action});
 const full=[1,3,4,6,8];
 assert.equal(edit(full,3).kind,'select');
 assert.equal(edit(full,5).kind,'full');
 assert.equal(edit([1,4,6],2).index,1);
 assert.equal(edit(full,1,'remove').next,3);
 assert.equal(edit([8],8,'remove').next,null);
 assert.throws(()=>edit([3,1],2));
 const empty={enabled:false,scope:'BATTLE',condition_id:0,attack_correction:0,defense_correction:0,speed_correction:0,skill_activation_correction:0,skill_power_correction:0};
 const board=(positions)=>context.toolsPreview('formation.editor_board',{positions});
 const active={...empty,enabled:true,attack_correction:-1,speed_correction:2,skill_power_correction:3};
 const results=board([active,empty,{...empty,enabled:true}]);
 assert.equal(results[0].label,'攻DOWN1  速UP2');
 assert.equal(results[0].effectless,false);
 assert.equal(results[1].label,'効果なし');
 assert.equal(results[1].effectless,true);
 assert.equal(results[2].effectless,true);
 assert.throws(()=>board([{...active,enabled:false}]));
 const redirect=(amount,direction)=>context.toolsPreview('formation.editor_redirect_amount',{amount,direction});
 assert.equal(redirect(-3,'UP'),3);
 assert.equal(redirect(3,'DOWN'),-3);
 assert.equal(redirect(0,'DOWN'),0);
 assert.throws(()=>redirect(11,'UP'));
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
 const status=context.toolsPreview('quest.editor_route_status',{
  rows:[['gone',4],['next',4],['another',3]],
  buttons:['next','another','unused'],quest_ids:[3]
 });
 assert.equal(status.unmapped,1);
 assert.deepEqual(Array.from(status.issues),['missing_button','missing_quest','resolved']);
});

test('gacha text and picker share candidate rules while preserving input order',()=>{
 const table={R:[1],SR:[],SSR:[],UR:[]};
 const input={table,rarity:'SR',valid_ids:[1,2,3,4,5]};
 const paste=raw=>context.toolsPreview('gacha.editor_add_text',{...input,raw});
 const picked=context.toolsPreview('gacha.editor_add',{...input,values:['5','2','4','3']});
 assert.equal(JSON.stringify(paste('\uFEFF5、2，4;3\n')),JSON.stringify(picked));
 assert.throws(()=>paste('2,1'),/duplicate candidate/);
 assert.throws(()=>paste(' \t、;'),/Select candidates/);
 assert.throws(()=>paste('2\u00853'));
 assert.deepEqual(table.SR,[]);
});

test('decimal IDs preserve field-specific ranges and reject malformed browser input',()=>{
 for(const field of ['quest','enemy','drop_item','character_preview']){
  for(const text of ['','01','+1',' 1','1.0','1e2','\uFF11','\uD800']){
   assert.equal(context.validEditorId(field,text),false);
  }
  assert.equal(context.validEditorId(field,'0'),field!=='drop_item');
  assert.equal(context.validEditorId(field,'4294967295'),true);
  assert.equal(context.validEditorId(field,'4294967296'),field==='character_preview');
 }
});
