'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const {context,readWeb,runEditor}=require('./fixture.cjs');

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
 runEditor(editor,'motion/editor.js');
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
});

test('motion playback draws the last tick before stopping and resetting',()=>{
 const core=context.toolsCore();
 let callback;
 const drawn=[],editor=vm.createContext({
  state:{motion:{markers:[]},motionTick:0},$:()=>null,performance:{now:()=>0},
  toolsCore:()=>core,requestAnimationFrame(fn){callback=fn;return 1;},
  cancelAnimationFrame(){callback=null;},
  MotionStage:{sample(tick){drawn.push(tick);return {};},draw(){}},
 });
 runEditor(editor,'motion/editor.js');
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
 const source=readWeb('motion/stage.js');
 const marker='return {draw,mount,sample};';
 assert.ok(source.includes(marker),'MotionStage export list has changed');
 vm.runInContext(source.replace(marker,'return {frameRequest};'),stage);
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
