'use strict';
function setDocument(tool,payload){state.doc={data:clone(payload.data),path:payload.path,hash:payload.sha256,original:clone(payload.data),findings:payload.findings||[],demo:!!payload.demo};state.docType=tool;state.dirty=false;state.pendingSceneDraft=null;state.history=[];state.future=[];state.questEnemyKey=null;state.questWave=Object.keys(payload.data).find(k=>/^wave\d+$/.test(k))||'wave1';state.sceneSelected='';if(tool==='scene'&&typeof SceneStudio!=='undefined')SceneStudio.reset()}
function changeDoc(fn,{coalesceWith=null}={}){
 if(!state.doc)return;
 // Continuous keyboard edits may reuse their own latest undo snapshot.
 const merging=coalesceWith!==null&&state.history.at(-1)===coalesceWith&&!state.future.length;
 const before=merging?null:clone(state.doc.data);
 fn(state.doc.data);
 // Some native number fields dispatch both change and blur/change events.
 // A no-op must not create an extra Undo step or discard Redo history.
 if(!merging){
  if(JSON.stringify(before)===JSON.stringify(state.doc.data))return;
  state.history.push(before);
  if(state.history.length>60)state.history.shift();
 }
 if(state.docType==='scene')state.doc.editRevision=(state.doc.editRevision??0)+1;
 state.future=[];state.dirty=!state.doc.hash||JSON.stringify(state.doc.data)!==JSON.stringify(state.doc.original);if(state.dirty)scheduleDraft();
 // Update status without replacing an active editor input.
 if(state.docType==='quest')updateDocStatus();
 return state.history.at(-1);
}
function scheduleDraft(){
 if(!state.doc||!['quest','scene'].includes(state.docType))return;
 if(state.docType==='scene'&&state.pendingSceneDraft)return; // Preserve unresolved recovery data.
 clearTimeout(state.draftTimer);
 const current=state.doc,tool=state.docType;
 state.draftTimer=setTimeout(()=>attempt(async()=>{
  if(current!==state.doc||!state.dirty)return;
  await api('/api/draft/save',{tool,path:current.path,data:current.data,source_sha256:current.hash});
 }),700);
}
async function offerDraftRecovery(tool,path){
 const doc=state.doc,epoch=routeEpoch;
 const data=await api(`/api/draft?tool=${encodeURIComponent(tool)}&path=${encodeURIComponent(path)}`);
 const draft=data.draft;
 if(!draft||!currentRoute(epoch,tool)||state.doc!==doc||state.docType!==tool||state.doc.path!==path||state.dirty)return;
 const sourceUnchanged=draft.source_sha256===state.doc.hash;
 if(tool==='scene'){
  state.pendingSceneDraft=draft;
  if(typeof SceneStudio!=='undefined')SceneStudio.updateDraftStatus();
  return;
 }
 const message=`${draft.saved_at}の下書きがあります。${sourceUnchanged?'':'元ファイルの内容が下書き作成時から変更されています。'}
復旧すると編集中の表示が下書きに置き換わります。`;
 if(confirm(message)){state.doc.data=clone(draft.data);state.dirty=true;rerenderDoc();notice('下書きから編集状態を復旧しました。')}
}
function compareDraftDocuments(left,right){
 const rows=[];let total=0,visited=0;
 const plain=x=>x!==null&&typeof x==='object'&&!Array.isArray(x);
 const read=x=>x===undefined?'（なし）':JSON.stringify(x);
 function visit(a,b,path,depth){
  if(visited++>100000){total++;return;}
  if(Object.is(a,b))return;
  if(depth<20&&plain(a)&&plain(b)){
   for(const key of new Set([...Object.keys(a),...Object.keys(b)])){
    if(total>10000)break;
    visit(a[key],b[key],path?path+'.'+key:key,depth+1);
   }
   return;
  }
  const before=read(a),after=read(b);
  if(before===after)return;
  total++;
  if(rows.length<180)rows.push({path:path||'（全体）',before,after});
 }
 visit(left,right,'',0);
 return {rows,total};
}
function showSceneDraftReview(){
 const d=state.pendingSceneDraft,doc=state.doc;
 if(!d||!doc||state.docType!=='scene')return;
 const original=compareDraftDocuments(doc.original,d.data);
 const current=compareDraftDocuments(doc.data,d.data);
 const sameSource=d.source_sha256===doc.hash;
 const readValue=text=>esc(text.length>300?text.slice(0,300)+'…':text);
 function markup(diff){
  return `<p>${diff.total}項目が異なります。${diff.total>diff.rows.length?`（先頭${diff.rows.length}件を表示）`:''}</p>`+
   (diff.rows.length?`<div class="draft-diff-table"><table><thead><tr><th>項目</th><th>比較元</th><th>下書き</th></tr></thead><tbody>`+
    diff.rows.map(row=>`<tr><td><code>${esc(row.path)}</code></td><td><code>${readValue(row.before)}</code></td><td><code>${readValue(row.after)}</code></td></tr>`).join('')+
    `</tbody></table></div>`:'<p>差分はありません。</p>');
 }
 const host=$('#modal-host');host.returnFocus=document.activeElement;$('.app-shell').inert=true;
 host.innerHTML=`<div class="dialog-backdrop"><div class="dialog scene-draft-dialog" role="dialog" aria-modal="true" aria-label="シーン下書きの差分確認">
  <h2>シーン下書きの確認</h2><p>下書き作成日時: ${esc(d.saved_at||'不明')}</p>
  ${sameSource?'<p>元ファイルは下書き作成時から変更されていません。</p>':'<p class="draft-conflict">元ファイルが下書き作成時から変更されています。差分を確認してください。</p>'}
  <details open><summary>保存済みファイルと下書きの差分</summary>${markup(original)}</details>
  <details><summary>現在編集中の画面と下書きの差分</summary>${markup(current)}</details>
  <p class="muted">下書きを反映すると現在の編集内容が置き換わります。元のシーンファイルは「保存」を押すまで変更されません。</p>
  <div class="actions"><button type="button" class="btn ghost" data-draft-close>閉じる（下書きを残す）</button>
  <button type="button" class="btn secondary" data-draft-discard>反映せず下書きを削除</button>
  <button type="button" class="btn danger" data-draft-restore>現在の画面へ反映して下書きを削除</button></div></div></div>`;
 const close=closeDialog;const controls=[...host.querySelectorAll('button')];
 host.querySelector('[data-draft-close]').onclick=close;host.querySelector('[data-draft-close]').focus();
 async function finish(restore){
  if(state.pendingSceneDraft!==d||state.doc!==doc||controls.some(b=>b.disabled))return;
  controls.forEach(b=>b.disabled=true);
  // Delete first; do not claim deletion if the bridge refuses the operation.
  try{await api('/api/draft/remove',{tool:'scene',path:doc.path});}
  catch(error){controls.forEach(b=>b.disabled=false);notice(error.message,true);return;}
  state.pendingSceneDraft=null;
  if(restore){
   state.history.push(clone(doc.data));if(state.history.length>60)state.history.shift();
   state.future=[];doc.data=clone(d.data);state.dirty=true;rerenderDoc();
  }else SceneStudio.updateDraftStatus();
  close();notice(restore?'下書きを編集画面へ反映しました。保存するとJSONへ反映されます。':'下書きを削除しました。現在の編集内容は維持されています。');
 }
 host.querySelector('[data-draft-discard]').onclick=()=>finish(false);
 host.querySelector('[data-draft-restore]').onclick=()=>finish(true);
}
function undoDoc(){if(!state.history.length||!state.doc)return;state.future.push(clone(state.doc.data));state.doc.data=state.history.pop();state.dirty=!state.doc.hash||JSON.stringify(state.doc.data)!==JSON.stringify(state.doc.original);if(state.dirty)scheduleDraft();rerenderDoc()}
function redoDoc(){if(!state.future.length||!state.doc)return;state.history.push(clone(state.doc.data));state.doc.data=state.future.pop();state.dirty=!state.doc.hash||JSON.stringify(state.doc.data)!==JSON.stringify(state.doc.original);if(state.dirty)scheduleDraft();rerenderDoc()}
function rerenderDoc(){state.docType==='quest'?renderQuest():renderScene()}
function updateDocStatus(){
 if(!state.doc)return;
 if(state.docType==='scene'){SceneStudio.updateToolbar();return;}
 const bar=$('#quest-doc-toolbar');if(!bar)return;
 const path=bar.querySelector('.tag'),status=bar.querySelector('.badge');
 path.textContent=state.doc.path;status.textContent=state.dirty?'未保存':'保存済み';status.className=state.dirty?'badge warn':'badge ok';
 bar.querySelector('[data-action=doc-save]').disabled=!state.dirty;
 bar.querySelector('[data-action=doc-undo]').disabled=!state.history.length;
 bar.querySelector('[data-action=doc-redo]').disabled=!state.future.length;
}
function updateDocFindings(){
 if(state.docType==='scene'){SceneStudio.refreshFindings();return;}
 const host=$('#quest-findings');if(host)host.innerHTML=findingsHTML(state.doc.findings||[]);
}
async function validateDoc(){
 const d=state.doc,tool=state.docType;if(!d)return;
 const snapshot=clone(d.data);
 const result=await api('/api/document/validate',{tool,path:d.path,data:snapshot});
 if(state.doc!==d||state.docType!==tool)return;
 if(JSON.stringify(d.data)!==JSON.stringify(snapshot)){notice('検証中に編集内容が変更されました。再検証してください。',true);return;}
 d.findings=result.findings;updateDocFindings();notice(result.valid?'検証完了：保存可能です。':'検証エラーがあります。',!result.valid);
}
let savingDocument=null;
async function saveDoc(){
 const d=state.doc,tool=state.docType;if(!d||savingDocument===d)return;
 if(tool==='scene'&&state.pendingSceneDraft){showSceneDraftReview();notice('保存前に未解決の下書きを確認してください。',true);return;}
 const oldPath=d.path;
 // A snapshot must be used for both the request and the new saved baseline.
 // Subsequent edits must stay marked as unsaved even if an older request finishes.
 const snapshot=clone(d.data);
 clearTimeout(state.draftTimer);
 savingDocument=d;
 try{
  const result=await api('/api/document/save',{tool,path:oldPath,data:snapshot,expected_sha256:d.hash,overwrite:!!d.hash});
  if(state.doc!==d||state.docType!==tool)return;
  d.path=result.path;d.hash=result.sha256;d.original=clone(snapshot);
  state.dirty=JSON.stringify(d.data)!==JSON.stringify(snapshot);
  if(state.dirty)scheduleDraft();
  else{
   await attempt(()=>api('/api/draft/remove',{tool,path:oldPath}));
   if(oldPath!==result.path)await attempt(()=>api('/api/draft/remove',{tool,path:result.path}));
  }
  if(state.doc!==d||state.docType!==tool)return;
  updateDocStatus();
  let refreshError=null;
  if(tool==='quest'||tool==='scene'){try{await reloadFileList(tool);}catch(error){refreshError=error;}}
  if(state.doc!==d||state.docType!==tool)return;
  const savedMessage=`保存しました: ${result.path}${result.backup?'（バックアップ作成済み）':''}${state.dirty?'（保存後の変更は未保存）':''}`;
  notice(refreshError?`${savedMessage}\nファイル一覧の更新に失敗しました。「更新」で再試行してください。\n${refreshError.message}`:savedMessage,Boolean(refreshError));updateDocStatus();
 }catch(error){if(state.doc===d&&state.dirty)scheduleDraft();throw error;}
 finally{if(savingDocument===d)savingDocument=null;}
}
function findingsHTML(items){return items.length?`<div class="panel"><h3>検証結果（${items.length}件）</h3><div class="validation-findings">${items.map(x=>`<p><span class="badge ${x.severity==='error'?'error':'warn'}">${esc(x.severity)}</span> ${esc(x.message)}</p>`).join('')}</div></div>`:''}
function docToolbar(tool){return `<div class="toolbar" id="quest-doc-toolbar"><span class="tag">${esc(state.doc.path)}</span>${state.dirty?'<span class="badge warn">未保存</span>':'<span class="badge ok">保存済み</span>'}${button('元に戻す','doc-undo','ghost mini',state.history.length?'':'disabled')}${button('やり直す','doc-redo','ghost mini',state.future.length?'':'disabled')}${button('検証','doc-validate','secondary')}${button('保存','doc-save','',!state.dirty?'disabled':'')}${tool==='quest'?button('分類・表示設定','quest-metadata','ghost')+button('初回クリア報酬','quest-clear-rewards','secondary'):button('別名保存','doc-save-as','ghost')}${button('JSON編集','doc-json','ghost')}</div>`}
function wireDocToolbar(){const handlers={'doc-undo':undoDoc,'doc-redo':redoDoc,'doc-validate':()=>attempt(validateDoc),'doc-save':()=>attempt(saveDoc),'doc-json':()=>showJsonEditor(),'quest-metadata':()=>attempt(openQuestMetadata),'doc-save-as':()=>askText('保存先を変更',state.docType==='quest'?'保存先（out/quest/ 以下）':'保存先（out/scene/ 以下）',state.doc.path,v=>{state.doc.path=v;state.doc.hash=null;state.dirty=true;rerenderDoc();return true})};Object.entries(handlers).forEach(([id,cb])=>{const b=$(`[data-action=${id}]`);if(b)b.onclick=cb})}
function showJsonEditor(){const text=JSON.stringify(state.doc.data,null,2);modal('JSON（高度な編集）',`<textarea id="json-code" class="json-source" spellcheck="false">${esc(text)}</textarea>`,async host=>{let val;const raw=$('#json-code',host).value;if(state.docType==='quest')await api('/api/quest/json-check',{text:raw});try{val=JSON.parse(raw)}catch(e){notice(e.message,true);return false}if(!val||Array.isArray(val)||typeof val!=='object'){notice('最上位のJSONオブジェクトが必要です。',true);return false}changeDoc(d=>{Object.keys(d).forEach(k=>delete d[k]);Object.assign(d,val)});rerenderDoc();return true},'反映')}
