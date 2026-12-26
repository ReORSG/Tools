'use strict';
const toolsEncoder=new TextEncoder();
const toolsDecoder=new TextDecoder();
let toolsPreviewCore=null;
function decodeEmbeddedBytes(base64){
 // atob yields one code unit per byte. Avoid an intermediate array of boxed characters.
 const binary=atob(base64),bytes=new Uint8Array(binary.length);
 for(let i=0;i<binary.length;i++)bytes[i]=binary.charCodeAt(i);
 return bytes;
}
function toolsCore(){
 if(!toolsPreviewCore){
  const bytes=decodeEmbeddedBytes(window.__TOOLS_PREVIEW_WASM_B64__);
  toolsPreviewCore=new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
 }
 return toolsPreviewCore;
}
function prepareToolsInput(request){
 const core=toolsCore(),bytes=toolsEncoder.encode(JSON.stringify(request));
 const ptr=core.tools_input(bytes.length);
 if(!ptr)throw Error('Tools preview input exceeds size limit');
 new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
 return core;
}
function toolsPreview(operation,input){
 const core=prepareToolsInput({operation,input});
 const length=core.tools_invoke();
 if(!length)throw Error('Tools preview result is empty');
 const result=JSON.parse(toolsDecoder.decode(new Uint8Array(core.memory.buffer,core.tools_output(),length)));
 if(!result.ok)throw Error(result.error);
 return result.data;
}
function validEditorId(field,text){
 // Unicode mode matches isolated surrogates, leaving valid pairs for Rust to validate.
 if(/[\uD800-\uDFFF]/u.test(text))return false;
 return toolsPreview('editor.valid_id',{field,text});
}
async function loadRuntimeModule(name){
 const chunks=[];
 let offset=0,total=null;
 do{
  const result=await api('/api/runtime/module?name='+name+'&offset='+offset,undefined,{quiet:true});
  if(!result||typeof result.base64!=='string'||!Number.isSafeInteger(result.next)||!Number.isSafeInteger(result.total)||
     result.next<=offset||result.next>result.total||(total!==null&&result.total!==total))throw Error('Runtime module transfer failed');
  total=result.total;offset=result.next;chunks.push(result.base64);
 }while(offset<total);
 return chunks.join('');
}

// A single byte mask avoids decoding a list of JSON indices on each keystroke.
function searchRows(rows,query,label){
 const normalized=query.trim().toLowerCase();
 if(!normalized)return rows.slice();
 const matches=[];
 const batchSize=4096;
 for(let offset=0;offset<rows.length;offset+=batchSize){
  const batch=rows.slice(offset,offset+batchSize);
  const core=prepareToolsInput([normalized,batch.map(row=>label(row).toLowerCase())]);
  const count=core.tools_search();
  if(count!==batch.length)throw Error('Invalid search result length');
  const mask=new Uint8Array(core.memory.buffer,core.tools_output(),count);
  for(let i=0;i<count;i++)if(mask[i])matches.push(batch[i]);
 }
 return matches;
}

// Atlas frame arrays come from a read-only snapshot. Keep only its identity on the JS side.
let uploadedFrames=new WeakSet();
function atlasFrameAt(sheet,rect,event){
 const {frames,image_size}=sheet;
 if(!frames.length)return undefined;
 const core=toolsCore();
 if(!uploadedFrames.has(frames)){
  const pointer=core.tools_atlas_frames(frames.length);
  if(!pointer)throw Error('Atlas frame buffer exceeds size limit');
  uploadedFrames=new WeakSet();
  const buffer=new Float64Array(core.memory.buffer,pointer,frames.length*4);
  let offset=0;
  for(const frame of frames){
   buffer[offset++]=frame.x;
   buffer[offset++]=frame.y;
   buffer[offset++]=frame.packed_width;
   buffer[offset++]=frame.packed_height;
  }
  uploadedFrames.add(frames);
 }
 const index=core.tools_atlas_hit(event.clientX,event.clientY,rect.left,rect.top,
  rect.width,rect.height,image_size[0],image_size[1]);
 return frames[index];
}
