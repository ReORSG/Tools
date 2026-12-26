'use strict';
async function reorderQuestFiles(paths){
 if(state.questIndex?.reorder_locked){notice('Quest遷移辞書が登録済みまたは確認不能のため、再採番できません。',true);return;}
 if(state.dirty){notice('編集中のクエストを保存してから並べ替えてください。',true);return}
 if($('#file-filter')?.value.trim()){notice('並べ替える場合は検索条件を解除してください。',true);return}
 const current=state.questIndex?.items||[];
 if(paths.length!==current.length || paths.every((p,i)=>p===current[i].path))return;
 if(!confirm('クエストの順序に合わせてファイル名のIDを1から振り直します。\n他のデータがクエストIDを参照している場合は更新が必要です。続行しますか？'))return;
 const epoch=routeEpoch;
 const result=await lockScreen(()=>api('/api/quest/reorder',{ordered_paths:paths,revision:state.questIndex.revision}));
 if(!result||!currentRoute(epoch,'quest'))return;
 const previous=state.doc?.path;
 if(state.docType==='quest'&&previous){
  const moved=result.moved.find(item=>item.from===previous);
  if(moved)state.doc.path=moved.to;
 }
 state.questIndex=result;state.files=result.items;
 drawFileList('quest');
 if(state.docType==='quest'&&state.doc)renderQuest();
 notice('クエストを並べ替え、IDを再採番しました。');
}
function moveQuestFile(path,delta){
 const paths=(state.questIndex?.items||[]).map(x=>x.path);
 const from=paths.indexOf(path),to=from+delta;
 if(from<0||to<0||to>=paths.length)return;
 paths.splice(from,1);paths.splice(to,0,path);
 attempt(()=>reorderQuestFiles(paths));
}
function editQuestTitle(path){
 const item=state.questIndex?.items.find(x=>x.path===path);
 if(!item)return;
 modal('クエスト表示名',`<div class="field"><label for="quest-title-value">ID ${item.id} の表示名（80文字以内）</label><input id="quest-title-value" maxlength="80" value="${esc(item.title)}" placeholder="表示名を入力"></div><p class="muted">ツール専用の管理ファイルに保存します。クエストJSONには追加しません。</p>`,async host=>{
  const value=$('#quest-title-value',host).value;
  const result=await api('/api/quest/title',{id:item.id,title:value,revision:state.questIndex.revision});
  state.questIndex=result;state.files=result.items;drawFileList('quest');
  notice('表示名を保存しました。');return true;
 },'保存');
}
function drawQuestFiles(){
 const list=$('#file-list');if(!list)return;const top=list.scrollTop;
 const filter=($('#file-filter')?.value||'').toLowerCase().trim();
 const items=state.questIndex?.items||[];
 const found=items.filter(e=>`${e.id} ${e.title} ${e.path}`.toLowerCase().includes(filter));
 setExplorerCount(found.length);
 if(state.questIndex?.reorder_locked)$('#file-count').textContent+=' / 辞書登録済み・再採番不可';
 const canReorder=!filter&&!state.questIndex?.reorder_locked;
 list.innerHTML=found.length?found.map(item=>`<div class="quest-file-row ${state.docType==='quest'&&state.doc?.path===item.path?'selected':''}" data-quest-item="${esc(item.path)}" draggable="${canReorder}">
  <span class="quest-drag-handle" title="ドラッグして順序変更" aria-hidden="true">⋮⋮</span>
  <button type="button" class="list-item quest-file-open" aria-pressed="${state.docType==='quest'&&state.doc?.path===item.path}" data-file="${esc(item.path)}" title="${esc(`#${item.id} ${item.title||'名称未設定'} — ${item.path}`)}">
    <strong>#${item.id} ${esc(item.title||'名称未設定')}</strong><small>${esc(item.path.split('/').pop())}</small>
  </button>
  <div class="quest-row-actions">
   <button type="button" class="btn ghost mini" data-quest-title="${esc(item.path)}" title="ツール内の表示名を編集">名称</button>
   <button type="button" class="btn ghost mini" data-quest-move="${esc(item.path)}" data-delta="-1" title="前へ移動" ${!canReorder||item.path===items[0]?.path?'disabled':''}>↑</button>
   <button type="button" class="btn ghost mini" data-quest-move="${esc(item.path)}" data-delta="1" title="後へ移動" ${!canReorder||item.path===items[items.length-1]?.path?'disabled':''}>↓</button>
  </div>
 </div>`).join(''):'<div class="blank">対象クエストがありません。</div>';
 list.scrollTop=top;
 if(state.questIndex?.unmanaged_files?.length)list.insertAdjacentHTML('afterbegin',`<div class="quest-unmanaged-warning">番号以外のJSON ${state.questIndex.unmanaged_files.length}件は再採番の対象外です。</div>`);
 list.querySelectorAll('[data-file]').forEach(b=>b.onclick=()=>attempt(async()=>{
  await openExplorerFile('quest',b.dataset.file);
 }));
 list.querySelectorAll('[data-quest-title]').forEach(b=>b.onclick=()=>editQuestTitle(b.dataset.questTitle));
 list.querySelectorAll('[data-quest-move]').forEach(b=>b.onclick=()=>moveQuestFile(b.dataset.questMove,Number(b.dataset.delta)));
 list.querySelectorAll('[data-quest-item]').forEach(row=>{
  row.addEventListener('dragstart',event=>{
   if(!canReorder||state.dirty){event.preventDefault();notice('保存後、検索を解除してから並べ替えてください。',true);return}
   event.dataTransfer.setData('text/plain',row.dataset.questItem);
   event.dataTransfer.effectAllowed='move';row.classList.add('dragging');
  });
  row.addEventListener('dragend',()=>row.classList.remove('dragging','drop-target'));
  row.addEventListener('dragover',event=>{if(!canReorder)return;event.preventDefault();event.dataTransfer.dropEffect='move';row.classList.add('drop-target')});
  row.addEventListener('dragleave',()=>row.classList.remove('drop-target'));
  row.addEventListener('drop',event=>{
   row.classList.remove('drop-target');if(!canReorder)return;event.preventDefault();
   const source=event.dataTransfer.getData('text/plain'),dest=row.dataset.questItem;
   const paths=(state.questIndex?.items||[]).map(x=>x.path);
   const from=paths.indexOf(source),to=paths.indexOf(dest);
   if(from<0||to<0||from===to)return;
   paths.splice(from,1);paths.splice(to,0,source);
   attempt(()=>reorderQuestFiles(paths));
  });
 });
}
