'use strict';
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const cwd=path.join(__dirname,'..');

const {binary}=require('./cargo_binary.cjs');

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
