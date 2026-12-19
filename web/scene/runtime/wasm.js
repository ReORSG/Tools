'use strict';

const ScenePreviewRuntime=(()=>{
 let previewClock;
 function clock(){
  if(!previewClock){
   const bytes=Uint8Array.from(atob(window.__SCENE_PREVIEW_WASM_B64__),char=>char.charCodeAt(0));
   previewClock=new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
  }
  return previewClock;
 }
 const previewEncoder=new TextEncoder(),previewDecoder=new TextDecoder();
 function readPreviewText(core,pointer,length){
  return previewDecoder.decode(new Uint8Array(core.memory.buffer,pointer,length));
 }
 function registryPlan(operation,input){
  const core=clock();
  writePreviewLayoutInput(core,JSON.stringify(input));
  const length=core[operation]();
  if(!length)throw Error('Invalid Scene registry input');
  return JSON.parse(readPreviewText(core,core.editor_registry_bytes(),length));
 }
 function copyInput(core,input){
  const bytes=previewEncoder.encode(input),ptr=core.preview_layout_buffer(bytes.length);
  if(!ptr)return false;
  new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
  return true;
 }
 function writePreviewLayoutInput(core,input){
  if(!copyInput(core,input))throw Error('Scene preview layout exceeds the size limit');
 }
 function validSceneName(name){
  const core=clock();
  writePreviewLayoutInput(core,name);
  return Boolean(core.preview_scene_name_valid());
 }
 function rasterKey(raw){
  const core=clock();
  if(!copyInput(core,raw))return null;
  const length=core.preview_raster_key();
  return length?readPreviewText(core,core.preview_raster_key_bytes(),length):null;
 }
 return {
  clock,readPreviewText,writePreviewLayoutInput,registryPlan,validSceneName,rasterKey,
  // Cleanup must not instantiate an unused preview.
  get current(){return previewClock;}
 };
})();
