'use strict';
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const cwd=path.join(__dirname,'..');

function binary(name,flags=[]){
 const output=execFileSync('cargo',['build','--offline','--locked',...flags,
  '--bin',name,'--message-format=json-render-diagnostics'],{cwd,encoding:'utf8'});
 const artifact=output.trim().split(/\r?\n/).map(line=>JSON.parse(line))
  .find(entry=>entry.target?.name===name&&entry.executable);
 if(!artifact)throw Error('Cargo did not produce '+name);
 return artifact.executable;
}

const wasmPath=process.env.SCENE_PREVIEW_TEST_WASM || binary('scene-preview-clock',
 ['--release','--target','wasm32-unknown-unknown']);
const wasm=fs.readFileSync(wasmPath).toString('base64');
// Use the same bridge as the hosting Python test. Standalone Node tests still build dev.
let bridge;
function sceneCommand(operation,input){
 bridge??=process.env.SCENE_LOGIC_BINARY?path.resolve(process.env.SCENE_LOGIC_BINARY):binary('scene-tools-bridge');
 return JSON.parse(execFileSync(bridge,[operation],{cwd,input:JSON.stringify(input),encoding:'utf8'}));
}

module.exports={wasm,sceneCommand};
