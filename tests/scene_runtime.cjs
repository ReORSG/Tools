'use strict';

const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const {wasm}=require('./scene_artifacts.cjs');

const readWeb=name=>fs.readFileSync(path.join(__dirname,'../web',name),'utf8');
const html=readWeb('index.html');
// Run the packaged Scene scripts in order. Filename handling belongs to the workspace.
const scripts=html.matchAll(/<script defer src="\/web\/(runtime\/wasm\.js|scene\/[^"]+\.js)"><\/script>/g);
const source=Array.from(scripts,match=>match[1])
 .filter(name=>name!=='scene/filename.js')
 .map(readWeb).join('\n');
const runtimeSource=['runtime/wasm.js','scene/runtime/wasm.js'].map(readWeb).join('\n');

function sceneContext(globals){
 return vm.createContext({
  TextEncoder,TextDecoder,atob,
  window:{__SCENE_PREVIEW_WASM_B64__:wasm,addEventListener(){}},
  ...globals,
 });
}

function previewRuntime(){
 const context=sceneContext();
 vm.runInContext(runtimeSource,context);
 return vm.runInContext('ScenePreviewRuntime',context);
}

function editorFixture(members){
 // Compile once per suite, keeping editor state and WASM memory local to each test.
 const marker='return {render,reset,readEntries,';
 assert.ok(source.includes(marker),'SceneStudio export list has changed');
 const script=new vm.Script(source.replace(marker,`${marker}${members},`));
 return (doc,globals={})=>{
  const context=sceneContext({
   state:{doc:{data:doc}},requestAnimationFrame(){},document:{addEventListener(){}},
   ...globals,
  });
  script.runInContext(context);
  const editor=vm.runInContext('SceneStudio',context);
  const runtime=vm.runInContext('ScenePreviewRuntime',context);
  return {context,editor,runtime};
 };
}

module.exports={editorFixture,previewRuntime};
