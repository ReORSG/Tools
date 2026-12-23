'use strict';
function renderFormation(){view.innerHTML='<section class="editor-screen formation-screen">'+titleBar('編成編集','',button('CSVを読み込む','formation-load','secondary'))+`<iframe id="formation-iframe" title="編成編集" class="workspace-iframe" src="about:blank"></iframe></section>`;
 const frame=$('#formation-iframe');
 const loadButton=$('[data-action=formation-load]');loadButton.disabled=true;
 frame.srcdoc=new TextDecoder('utf-8').decode(Uint8Array.from(atob(window.__FORMATION_HTML_B64__),x=>x.charCodeAt(0)));
 let importTicket=0;
 const loadCsv=async()=>{
  const ticket=++importTicket;const files=await readFiles('formation');if(!frame.isConnected||ticket!==importTicket)return;
  const selected=FORMATION_CSV_PATH;
  if(!files.some(file=>file.path===selected)){notice(selected+' がありません。',true);return}
  const doc=await api('/api/document/open',{tool:'formation',path:selected});if(!frame.isConnected||ticket!==importTicket)return;
  // Stage the source digest until the iframe confirms an actual import.
  formationImport={frame,ticket,path:selected,hash:doc.sha256};
  frame.contentWindow.postMessage({type:'formation_import',csv:doc.csv,importTicket:ticket},'*');
 };
 loadButton.onclick=()=>attempt(loadCsv);
}
let formationAutosaveTimer=null;
let formationPendingData=null,formationAutosaveInFlight=null,formationImport=null;
async function flushFormationAutosave(){
 clearTimeout(formationAutosaveTimer);
 if(formationAutosaveInFlight)await formationAutosaveInFlight;
 if(!formationPendingData)return;
 const data=formationPendingData,frame=$('#formation-iframe');formationPendingData=null;
 const request=(async()=>{
  try{
   await api('/api/formation/autosave',data);
   if(!formationPendingData&&frame?.isConnected)frame.contentWindow.postMessage({type:'formation_autosave_saved'},'*');
  }catch(error){
   if(!formationPendingData)formationPendingData=data;
   if(frame?.isConnected)frame.contentWindow.postMessage({type:'formation_autosave_error'},'*');
   notice(error.message,true);throw error;
  }
 })();
 formationAutosaveInFlight=request;
 try{await request;}finally{if(formationAutosaveInFlight===request)formationAutosaveInFlight=null;}
 if(formationPendingData)await flushFormationAutosave();
}
window.addEventListener('message',event=>{
 if(event.source!==$('#formation-iframe')?.contentWindow)return;
 if(event.data?.type==='formation_workspace_shortcut'){if($('#modal-host .dialog'))return;if(event.data.command==='find')openToolFinder();else if(event.data.command==='help')openShortcutHelp();return;}
 if(event.data?.type==='formation_ready'){$('[data-action=formation-load]').disabled=false;return;}
 if(event.data?.type==='formation_import_accepted'){
  const pending=formationImport;if(!pending||pending.frame.contentWindow!==event.source||pending.ticket!==event.data.importTicket)return;
  formationImport=null;
  state.formationPath=pending.path;state.formationHash=pending.hash;
  return;
 }
 if(event.data?.type==='formation_autosave_load'){
  const source=event.source;
  attempt(async()=>{
   try{await flushFormationAutosave();}catch{
    if(source===$('#formation-iframe')?.contentWindow){if(formationPendingData){source.postMessage({type:'formation_autosave_restore',state:formationPendingData},'*');source.postMessage({type:'formation_autosave_error'},'*');}else source.postMessage({type:'formation_autosave_load_error',message:'自動保存の読み込みに失敗しました。'},'*');}
    return;
   }
   try{const result=await api('/api/formation/autosave');
    if(source===$('#formation-iframe')?.contentWindow)source.postMessage({type:'formation_autosave_restore',state:result.state},'*');
   }catch(error){if(source===$('#formation-iframe')?.contentWindow)source.postMessage({type:'formation_autosave_load_error',message:error.message},'*');}
  });
  return;
 }
 if(event.data?.type==='formation_autosave_save'){
  formationPendingData=event.data.data;
  clearTimeout(formationAutosaveTimer);
  formationAutosaveTimer=setTimeout(()=>{flushFormationAutosave().catch(()=>{})},300);
  return;
 }
 if(event.data?.type==='formation_save'){
 const csv=event.data.csv;
 modal('編成CSVを保存',`<p>保存先：<code>./${FORMATION_CSV_PATH}</code></p><p class="muted">同名ファイルがある場合は、競合確認後に更新します。</p>`,async()=>{
  // A previously opened file retains its original hash so external edits are detected.
  let hash=state.formationHash;
  if(hash==null){
   const files=await readFiles('formation');
   if(files.some(file=>file.path===FORMATION_CSV_PATH)){
    const original=await api('/api/document/open',{tool:'formation',path:FORMATION_CSV_PATH});
    hash=original.sha256;
   }
  }
  const result=await api('/api/document/save',{tool:'formation',path:FORMATION_CSV_PATH,csv,expected_sha256:hash,overwrite:hash!=null});
  state.formationPath=FORMATION_CSV_PATH;
  state.formationHash=result.sha256;
  notice('編成CSVを保存しました。');
  return true;
 },'保存');
}});
