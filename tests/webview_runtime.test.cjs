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
