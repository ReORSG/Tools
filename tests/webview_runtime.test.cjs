'use strict';
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {context,createRuntime}=require('./webview/fixture.cjs');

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
 const transfer=createRuntime();
 transfer.api=async()=>({next:0,total:4,base64:'AAAA'});
 await assert.rejects(transfer.loadRuntimeModule('tools'),/transfer failed/);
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

test('formation grid selection wins over capacity and removal selects the first remaining grid',()=>{
 const edit=(grids,grid,action='select')=>context.toolsPreview('formation.editor_grid',{grids,grid,action});
 const full=[1,3,4,6,8];
 assert.equal(edit(full,3).kind,'select');
 assert.equal(edit(full,5).kind,'full');
 assert.equal(edit([1,4,6],2).index,1);
 assert.equal(edit(full,1,'remove').next,3);
 assert.equal(edit([8],8,'remove').next,null);
 assert.throws(()=>edit([3,1],2));
});

test('formation board distinguishes disabled and effectless positions',()=>{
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
});

test('formation correction direction controls the sign within the allowed range',()=>{
 const redirect=(amount,direction)=>context.toolsPreview('formation.editor_redirect_amount',{amount,direction});
 assert.equal(redirect(-3,'UP'),3);
 assert.equal(redirect(3,'DOWN'),-3);
 assert.equal(redirect(0,'DOWN'),0);
 assert.throws(()=>redirect(11,'UP'));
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

require('./webview/motion.cjs');
require('./webview/quest.cjs');
