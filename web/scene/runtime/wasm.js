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
 // The result buffers are reused. Never hold a WASM view across another call or await.
 function uvDrag(pointerX,pointerY){
  const core=clock(),ptr=core.preview_uv_drag_at(pointerX,pointerY);
  if(!ptr)return null;
  const [x,y,w,h]=new Uint32Array(core.memory.buffer,ptr,4);
  return {x,y,w,h};
 }
 function uvOverlay({x,y,w,h}){
  const core=clock(),ptr=core.preview_uv_handle_points(x,y,w,h);
  if(!ptr){
   // A draft outside the texture still has a projected outline, without handles.
   const project=(x,y,axis)=>core.preview_uv_project(x,y,axis);
   return {left:project(x,y,0),top:project(x,y,1),right:project(x+w,y+h,0),bottom:project(x+w,y+h,1),points:[]};
  }
  const points=new Float64Array(core.memory.buffer,ptr,16).slice();
  return {left:points[0],top:points[1],right:points[8],bottom:points[9],points};
 }
 function sheetRequest(frame,duration){
  const core=clock(),ptr=core.preview_sheet_request(frame,duration);
  const words=new Uint32Array(core.memory.buffer,ptr,3);
  return {start:words[0],count:words[1],next:words[2]};
 }
 function sheetFrames(start,count,pages){
  const core=clock(),frames=new Map();
  for(const page of pages){
   const ptr=core.preview_sheet_page(start,count,page.start,page.count,page.columns,page.tileWidth,page.tileHeight);
   if(!ptr)throw Error('Invalid Scene sheet frame range');
   const words=new Uint32Array(core.memory.buffer,ptr,count*4);
   for(let i=0;i<count;i++){
    const offset=i*4,frame=start+i;
    // A zero-width crop belongs to another page. Keep the first matching image.
    if(!words[offset+2]||frames.has(frame))continue;
    frames.set(frame,{image:page.image,crop:Array.from(words.subarray(offset,offset+4))});
   }
  }
  return frames;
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
 function validFilename(name){
  const core=clock();
  writePreviewLayoutInput(core,name);
  return Boolean(core.editor_scene_filename_valid());
 }
 function sceneCandidates(files){
  const core=clock();
  // No await between append and finish. The input buffer belongs to this WASM instance.
  if(!Array.isArray(files))throw Error('Invalid Scene files');
  // Keep each packet below the input limit even for malformed or deeply nested paths.
  const batchSize=4096,maxPathUnits=256;
  try{
   for(let start=0;start<files.length;start+=batchSize){
    const paths=files.slice(start,start+batchSize).map(file=>{
     const path=String(file.path);
     return path.length>maxPathUnits?'':path.replace(/[\uD800-\uDFFF]/gu,'\uFFFD');
    });
    writePreviewLayoutInput(core,JSON.stringify(paths));
    if(!core.editor_scene_candidates_append())throw Error('Invalid Scene candidates');
   }
  }catch(error){
   core.editor_scene_candidates_finish(true);
   throw error;
  }
  const length=core.editor_scene_candidates_finish(false);
  if(!length)throw Error('Invalid Scene candidate list');
  return JSON.parse(readPreviewText(core,core.editor_scene_candidates_bytes(),length));
 }
 function rasterKey(raw){
  const core=clock();
  if(!copyInput(core,raw))return null;
  const length=core.preview_raster_key();
  return length?readPreviewText(core,core.preview_raster_key_bytes(),length):null;
 }
 return {
  clock,uvDrag,uvOverlay,sheetRequest,sheetFrames,readPreviewText,writePreviewLayoutInput,registryPlan,validSceneName,validFilename,sceneCandidates,rasterKey,
  // Cleanup must not instantiate an unused preview.
  get current(){return previewClock;}
 };
})();
