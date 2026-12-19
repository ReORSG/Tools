'use strict';
// All references are explicitly selected or imported; a SID range is only a hint.
const QuestRouteStudio=(()=>{
 const PAGE_SIZE=50,SUGGESTION_LIMIT=100,MAX_IMPORT_BYTES=5*1024*1024;
 let model=null,rows=[],page=0,filter='',kind='',buttons=new Set(),quests=new Map();
 const storyLabel=ident=>{const s=quests.get(ident)?.story;return s?`${s.kind} 第${s.part}部 / ID ${s.incremental} / 話数 ${s.episode}`:'採番範囲外・分類未確定';};
 const issue=([key,id])=>!buttons.has(key)?'ボタン未確認':!quests.has(id)?'Questなし':'参照候補あり';
 const dirty=()=>{state.dirty=true;};
 async function start(){
  const epoch=routeEpoch;view.innerHTML='<div class="blank">辞書と参照元を読み込んでいます。</div>';
  try{
   const data=await api('/api/quest-routes/open');if(!currentRoute(epoch,'quest_routes'))return;
   model=data;rows=data.rows;buttons=new Set(data.buttons);quests=new Map(data.quests.map(q=>[q.id,q]));page=0;filter='';kind='';state.dirty=false;draw();
  }catch(error){if(currentRoute(epoch,'quest_routes'))showInitialLoadFailure(error.message,start);}
 }
 function draw(){
  view.innerHTML=`<section class="editor-screen quest-route-screen">${titleBar('ストーリー・Quest遷移辞書','',button('再読込','route-reload')+button('一括取込','route-import')+button('参照検証','route-validate')+button('辞書を保存','quest-routes-save','primary'))}
   <div class="panel route-summary"><p><strong>保存先：</strong><code>${esc(model.path)}</code></p><p>Sceneの正式キーと、実在するQuestID（ストーリーではsidと同じ数値）の対応を登録します。採番範囲の表示は分類候補であり、実在話・章・解放条件の確定ではありません。</p>
   <div class="route-metrics"><span>Sceneボタン候補 <strong>${buttons.size}</strong>件</span><span>Questファイル <strong>${quests.size}</strong>件</span><span id="route-total"></span><span id="route-unmapped"></span></div>
   ${model.scene_sha256===null?'<p class="route-warning">out/scene/quest_select.json がありません。Sceneを保存して再読込してください。</p>':''}
   ${model.ambiguous.length?`<p class="route-warning">同名ボタン ${model.ambiguous.length}件を候補から除外しました。Sceneで一意にしてください。</p>`:''}
   <p class="muted">正式キーが保存済みSceneの一意なボタン名と一致する対応だけを登録できます。騎士伝・未確定イベントの採番や実在話の補完は行いません。</p></div>
   <div class="panel route-list-panel"><div class="toolbar"><label for="route-search">検索</label><input id="route-search" placeholder="ボタンキー・QuestID・分類" value="${esc(filter)}" autocomplete="off"><label for="route-kind">分類候補</label><select id="route-kind">${opt(['','オルタンシア伝','外伝','ゼロ','リローデッド','分類未確定','参照未解決'],kind)}</select>${button('対応を追加','route-add','primary')}</div>
   <div class="toolbar"><button type="button" class="btn secondary mini" id="route-prev">前へ</button><span id="route-page" role="status"></span><button type="button" class="btn secondary mini" id="route-next">次へ</button></div>
   <div class="route-table-wrap"><table class="route-table"><thead><tr><th scope="col">ボタンキー</th><th scope="col">QuestID / sid</th><th scope="col">分類候補</th><th scope="col">参照状態</th><th scope="col">操作</th></tr></thead><tbody id="route-rows"></tbody></table></div><p class="muted">参照候補あり＝名前・ファイルの存在確認のみ。参照検証ではQuestの構造も確認します。</p></div></section>`;
  $('#route-kind').options[0].textContent='すべて';
  $('#route-search').oninput=e=>{filter=e.target.value;page=0;drawRows();};
  $('#route-kind').onchange=e=>{kind=e.target.value;page=0;drawRows();};
  $('#route-prev').onclick=()=>{page--;drawRows();};$('#route-next').onclick=()=>{page++;drawRows();};
  $('[data-action=route-reload]').onclick=()=>{if(!state.dirty||confirm('未保存の辞書変更を破棄して再読込しますか？'))start();};
  $('[data-action=route-add]').onclick=()=>edit(-1);
  $('[data-action=route-import]').onclick=bulk;
  $('[data-action=route-validate]').onclick=()=>attempt(()=>lockScreen(async()=>{const epoch=routeEpoch;const result=await api('/api/quest-routes/validate',{rows,scene_sha256:model.scene_sha256});if(currentRoute(epoch,'quest_routes'))notice(`${result.count}件の参照・Quest構造を検証しました。正式な対応・実在話の確認は別途必要です。`);}));
  $('[data-action=quest-routes-save]').onclick=save;
  drawRows();
 }
 function drawRows(){
  const used=new Set(rows.map(row=>row[0]));
  $('#route-total').textContent=`辞書 ${rows.length}件`;
  $('#route-unmapped').textContent=`未登録ボタン候補 ${[...buttons].filter(key=>!used.has(key)).length}件（全件登録は不要）`;
  const candidates=rows.map((row,index)=>({row,index})).filter(({row})=>{
   const [key,id]=row,s=quests.get(id)?.story;
   return (!kind||(kind==='参照未解決'?issue(row)!=='参照候補あり':kind==='分類未確定'?!s:s?.kind===kind));
  });
  const indexed=searchRows(candidates,filter,({row:[key,id]})=>key+" "+id+" "+storyLabel(id));
  const pages=Math.max(1,Math.ceil(indexed.length/PAGE_SIZE));page=Math.max(0,Math.min(page,pages-1));
  $('#route-page').textContent=`${page+1}/${pages}ページ（${indexed.length?page*PAGE_SIZE+1:0}～${Math.min(indexed.length,(page+1)*PAGE_SIZE)} / ${indexed.length}件）`;
  $('#route-prev').disabled=page===0;$('#route-next').disabled=page+1===pages;
  $('#route-rows').innerHTML=indexed.slice(page*PAGE_SIZE,(page+1)*PAGE_SIZE).map(({row,index})=>`<tr><td class="mono">${esc(row[0])}</td><td class="mono">${row[1]}</td><td>${esc(storyLabel(row[1]))}</td><td>${esc(issue(row))}</td><td><div class="actions"><button type="button" class="btn secondary mini" data-route-edit="${index}">編集</button><button type="button" class="btn secondary mini" data-route-delete="${index}">削除</button></div></td></tr>`).join('')||'<tr><td colspan="5" class="muted">該当する対応がありません。「対応を追加」または「一括取込」を使用してください。</td></tr>';
  document.querySelectorAll('[data-route-edit]').forEach(b=>b.onclick=()=>edit(Number(b.dataset.routeEdit)));
  document.querySelectorAll('[data-route-delete]').forEach(b=>b.onclick=()=>{const index=Number(b.dataset.routeDelete);askConfirm('辞書から対応を削除',`${rows[index][0]} → ${rows[index][1]} を削除します。Quest原本は削除しません。`,()=>{rows.splice(index,1);dirty();drawRows();return true;});});
 }
 function edit(index){
  const row=index<0?['','']:rows[index];
  modal(index<0?'Quest対応を追加':'Quest対応を編集',`<p>保存済みの実ボタン名とQuestIDを完全一致で選択します。候補一覧は入力に応じて更新します。</p>${field('route-key','正式ボタンキー（実ボタン名と一致）',row[0],'text','list="route-key-options" autocomplete="off" autofocus')}<datalist id="route-key-options"></datalist><p class="muted" id="route-key-status"></p>${field('route-id','QuestID / sid（正規10進整数）',row[1],'text','list="route-id-options" inputmode="numeric" autocomplete="off"')}<datalist id="route-id-options"></datalist><p class="muted" id="route-id-status"></p>`,host=>{
   const key=$('#route-key',host).value,text=$('#route-id',host).value;
   if(!buttons.has(key))throw Error('保存済みSceneの一意なボタン名を完全一致で指定してください。');
   let questId;
   try{questId=toolsPreview('quest.editor_route_id',{text});}catch{questId=null;}
   if(questId===null||!quests.has(questId))throw Error('実在するQuestの正規10進IDを指定してください。');
   if(rows.some(([existing],i)=>existing===key&&index!==i))throw Error('ボタンキーが登録済みです。既存対応を編集してください。');
   const next=[key,questId];if(index<0)rows.push(next);else rows[index]=next;
   dirty();drawRows();return true;
  },'対応を反映');
  const key=$('#route-key'),id=$('#route-id'),used=new Set(rows.filter((_,i)=>i!==index).map(r=>r[0]));
  function keyOptions(){
   const matches=searchRows([...buttons].filter(k=>!used.has(k)),key.value,k=>k);
   $('#route-key-options').innerHTML=matches.slice(0,SUGGESTION_LIMIT).map(k=>`<option value="${esc(k)}"></option>`).join('');
   $('#route-key-status').textContent=buttons.has(key.value)?(used.has(key.value)?'登録済みのキーです。':'一意なボタン名が見つかりました。'):`候補 ${matches.length}件（最大${SUGGESTION_LIMIT}件表示。入力して絞り込み）`;
  }
  function idOptions(){
   const matches=[...quests.keys()].filter(n=>String(n).includes(id.value));
   $('#route-id-options').innerHTML=matches.slice(0,SUGGESTION_LIMIT).map(n=>`<option value="${n}" label="${esc(storyLabel(n))}"></option>`).join('');
   $('#route-id-status').textContent=quests.has(Number(id.value))&&id.value!==''?storyLabel(Number(id.value)):`候補 ${matches.length}件（最大${SUGGESTION_LIMIT}件表示）`;
  }
  key.oninput=keyOptions;id.oninput=idOptions;keyOptions();idOptions();
 }
 function bulk(){
  modal('確認済み対応を一括取込',`<p>既に確認した正式ボタンキーとQuestIDの対応をJSON Object、CSV、TSVで取り込みます。CSV/TSVの先頭行は button_key,quest_id の2列です。既存と異なる対応・重複キーは上書きせず拒否します。</p><div class="field"><label for="route-import-format">形式</label><select id="route-import-format"><option value="json">JSON</option><option value="csv">CSV</option><option value="tsv">TSV（タブ区切り）</option></select></div><div class="field"><label for="route-import-file">ローカルファイル（任意）</label><input type="file" id="route-import-file" accept=".json,.csv,.tsv,.txt"></div><div class="field"><label for="route-import-text">取込内容（貼り付け可）</label><textarea id="route-import-text" rows="9" spellcheck="false"></textarea></div>`,async host=>{
   const data=await api('/api/quest-routes/import',{format:$('#route-import-format',host).value,text:$('#route-import-text',host).value});
   const existing=new Map(rows),added=[];
   for(const [key,id] of data.rows){
    if(existing.has(key)){if(existing.get(key)!==id)throw Error(`既存の対応と競合しています: ${key}`);continue;}
    if(!buttons.has(key)||!quests.has(id))throw Error(`参照候補がありません: ${key} → ${id}`);
    added.push([key,id]);
   }
   if(added.length){rows=rows.concat(added);dirty();page=0;filter='';kind='';draw();}
   notice(`${added.length}件を追加しました。同一の既存対応 ${data.rows.length-added.length}件。`);return true;
  },'検査して取り込む');
  const input=$('#route-import-file'),text=$('#route-import-text'),format=$('#route-import-format');
  input.onchange=async()=>{const file=input.files?.[0];if(!file)return;if(file.size>MAX_IMPORT_BYTES){notice('取込ファイルは5MiBまでです。',true);return;}try{const decoded=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer());if(!text.isConnected||input.files?.[0]!==file)return;text.value=decoded;const ext=file.name.split('.').pop().toLowerCase();if(['json','csv','tsv'].includes(ext))format.value=ext;}catch(error){notice('UTF-8ファイルを読み込めませんでした。',true);}};
 }
 function save(){
  modal('Quest遷移辞書を保存',`<p>${rows.length}件を検証し、<code>${esc(model.path)}</code> に保存します。既存ファイルの外部変更を検出します。</p><label class="route-confirm"><input type="checkbox" id="route-confirm"> 実Sceneの正式キーと一致し、実在するQuest・ストーリー話への対応であることを確認しました。</label><p class="muted">UI-08 / QUEST-01の正式な対応が未確認の場合は保存しないでください。ストーリー原本・URL・分類情報は出力されません。</p>`,async host=>{
   if(!$('#route-confirm',host).checked)throw Error('実データとの対応確認が必要です。');
   const result=await api('/api/quest-routes/save',{rows,expected_sha256:model.sha256,scene_sha256:model.scene_sha256,confirmed:true});
   model.sha256=result.sha256;state.dirty=false;notice(`Quest遷移辞書を保存しました（${rows.length}件）。`);return true;
  },'検証して保存');
 }
 return {start};
})();
