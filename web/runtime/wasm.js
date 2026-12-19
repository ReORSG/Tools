'use strict';
const toolsEncoder=new TextEncoder();
const toolsDecoder=new TextDecoder();
let toolsPreviewCore=null;
function toolsPreview(operation,input){
 if(!toolsPreviewCore){
  const bytes=Uint8Array.from(atob(window.__TOOLS_PREVIEW_WASM_B64__),c=>c.charCodeAt(0));
  toolsPreviewCore=new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
 }
 const core=toolsPreviewCore,bytes=toolsEncoder.encode(JSON.stringify({operation,input}));
 const ptr=core.tools_input(bytes.length);
 if(!ptr)throw Error('Tools preview input exceeds size limit');
 new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
 const length=core.tools_invoke();
 if(!length)throw Error('Tools preview result is empty');
 const result=JSON.parse(toolsDecoder.decode(new Uint8Array(core.memory.buffer,core.tools_output(),length)));
 if(!result.ok)throw Error(result.error);
 return result.data;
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
