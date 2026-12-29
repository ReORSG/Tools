'use strict';
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');

const {binary}=require('../cargo_binary.cjs');
const wasmPath=binary('tools-preview',['--release','--manifest-path','rust_core/Cargo.toml',
 '--target','wasm32-unknown-unknown']);
const wasm=fs.readFileSync(wasmPath).toString('base64');
const readWeb=file=>fs.readFileSync(path.join(__dirname,'../../web',file),'utf8');
const runtime=new vm.Script(readWeb('runtime/wasm.js'),{filename:'runtime/wasm.js'});

function createRuntime(){
 const window={__TOOLS_PREVIEW_WASM_B64__:wasm};
 const context=vm.createContext({window,TextEncoder,TextDecoder,atob});
 runtime.runInContext(context);
 return context;
}

function runEditor(context,...files){
 for(const filename of files)vm.runInContext(readWeb(filename),context,{filename});
}

// Keep a single WASM instance across editor commands. Tests replacing globals use a fresh VM.
module.exports={context:createRuntime(),createRuntime,readWeb,runEditor};
