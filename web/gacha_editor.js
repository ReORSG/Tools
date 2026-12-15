'use strict';
/* Offline gacha table editor. Rarity rates are immutable specification values. */
const GachaStudio = (() => {
 const RARITIES = Object.freeze(['R', 'SR', 'SSR', 'UR']);
 const WEIGHTS = Object.freeze({R:81, SR:13, SSR:4, UR:2});
 const TENTH = Object.freeze({R:0, SR:88, SSR:8, UR:4});
 const VIEW_LIMIT = 120, PICKER_PAGE_SIZE = 50;
 let kind='rare', table={R:[], SR:[], SSR:[], UR:[]};
 let sourceHash=null, isExisting=false, master=null, masterPath='', files=[];
 let filter='', busy=false, generation=0;const pages=Object.fromEntries(RARITIES.map(r=>[r,0]));const resetPages=()=>RARITIES.forEach(r=>pages[r]=0);
 const blank=()=>({R:[],SR:[],SSR:[],UR:[]});
 const idSet=()=>new Set(master?.ids||[]);
 const validID=(v)=>/^(?:0|[1-9][0-9]*)$/.test(v) && Number.isSafeInteger(Number(v)) && Number(v)<=4294967294;
 function dirty(){state.dirty=true;updateHeader();updateSummary();}
 function updateHeader(){
  const node=$('#gacha-state');if(node)node.textContent=`${isExisting?'既存ファイル':'新規（未保存）'}${state.dirty?' / 未保存':''}`;
 }
 function guarded(action){attempt(async()=>{if(busy)return;const epoch=routeEpoch;busy=true;try{await action(epoch);}finally{if(currentRoute(epoch,'gacha'))busy=false;}});}
 function summaryMarkup(){
  const common=RARITIES.map(r=>{
   const n=table[r].length,percent=(w)=>n?(w/n).toFixed(6).replace(/0+$/,'').replace(/\.$/,'')+'%':'—';
   return `<tr><th>${r}</th><td>${n}</td><td>${WEIGHTS[r]}%</td><td>${percent(WEIGHTS[r])}</td><td>${kind==='rare'?TENTH[r]+'%':'通常枠と同じ'}</td><td>${kind==='rare'?percent(TENTH[r]):percent(WEIGHTS[r])}</td></tr>`;
  }).join('');
  return `<table><thead><tr><th>区分</th><th>候補数</th><th>通常枠</th><th>1候補／通常枠</th><th>10連最終枠</th><th>1候補／最終枠</th></tr></thead><tbody>${common}</tbody></table>`;
 }
 function updateSummary(){const host=$('#gacha-probabilities');if(host)host.innerHTML=summaryMarkup();}
 function renderRows(){
  for(const rarity of RARITIES){
   const list=table[rarity], host=$(`#gacha-rows-${rarity}`);if(!host)continue;
   const indices=list.map((id,index)=>({id,index})).filter(x=>!filter||`${x.id} ${master?.names?.[String(x.id)]||''}`.toLowerCase().includes(filter.toLowerCase()));
   const pageCount=Math.max(1,Math.ceil(indices.length/VIEW_LIMIT));pages[rarity]=Math.min(pages[rarity],pageCount-1);const first=pages[rarity]*VIEW_LIMIT;const scroller=host.closest('.gacha-list'),top=scroller.scrollTop;
   host.innerHTML=indices.slice(first,first+VIEW_LIMIT).map(({id,index})=>`<tr><td>${index+1}</td><td>${id}${master?.names?.[String(id)]?`<small class="gacha-character-name">${esc(master.names[String(id)])}</small>`:''}</td><td><button class="btn ghost mini" data-gacha-up="${rarity}:${index}" ${index===0?'disabled':''} title="順序を前へ">↑</button><button class="btn ghost mini" data-gacha-down="${rarity}:${index}" ${index===list.length-1?'disabled':''} title="順序を後へ">↓</button><button class="btn ghost mini" data-gacha-remove="${rarity}:${index}">削除</button></td></tr>`).join('');
   scroller.scrollTop=top;
   const message=$(`#gacha-count-${rarity}`);if(message)message.textContent=`${list.length}件`;
   const pager=$(`#gacha-page-${rarity}`);if(pager)pager.textContent=`${indices.length?first+1:0}～${Math.min(first+VIEW_LIMIT,indices.length)} / ${indices.length}件`;
   const prev=$(`[data-gacha-prev=${rarity}]`),next=$(`[data-gacha-next=${rarity}]`);prev.disabled=pages[rarity]===0;next.disabled=pages[rarity]>=pageCount-1;
   prev.onclick=()=>{pages[rarity]--;renderRows();scroller.scrollTop=0;};next.onclick=()=>{pages[rarity]++;renderRows();scroller.scrollTop=0;};
   host.querySelectorAll('[data-gacha-up], [data-gacha-down], [data-gacha-remove]').forEach(b=>{
    b.onclick=()=>{
     const action=b.hasAttribute('data-gacha-up')?'up':b.hasAttribute('data-gacha-down')?'down':'remove';
     const [r,pos]=b.getAttribute('data-gacha-'+action).split(':');
     const at=Number(pos),arr=table[r];
     if(busy)return;
     if(action==='remove')arr.splice(at,1);
     if(action==='up' && at>0)[arr[at-1],arr[at]]=[arr[at],arr[at-1]];
     if(action==='down' && at<arr.length-1)[arr[at],arr[at+1]]=[arr[at+1],arr[at]];
     dirty();renderRows();
    };
   });
  }
 }
 function addCandidates(rarity,values){
  if(!master)throw Error('先にCharacter Master CSVを読み込んでください。');
  const allowed=idSet(),seen=new Set(RARITIES.flatMap(r=>table[r]));
  for(const word of values){
   if(!validID(word))throw Error(`CharacterID ${word} は不正です。`);
   const id=Number(word);
   if(!allowed.has(id))throw Error(`CharacterID ${id} はCSVにありません。`);
   if(seen.has(id))throw Error(`CharacterID ${id} が重複します。`);
   seen.add(id);
  }
  if(!values.length)throw Error('追加するCharacterIDを選択してください。');
  for(const word of values)table[rarity].push(Number(word));
  filter='';$('#gacha-filter').value='';pages[rarity]=Math.floor((table[rarity].length-1)/VIEW_LIMIT);
  dirty();renderRows();
  const list=$(`#gacha-rows-${rarity}`).closest('.gacha-list');list.scrollTop=list.scrollHeight;
  notice(`${rarity}に${values.length}件追加しました。`);
 }
 function openPicker(rarity){
  if(!master){notice('先にCharacter Master CSVを読み込んでください。',true);return;}
  const assigned=new Map(RARITIES.flatMap(r=>table[r].map(id=>[id,r]))),chosen=new Set();
  let page=0;
  modal(`${rarity}の候補を選択`,`<div class="gacha-picker"><input id="gacha-picker-search" placeholder="ID・キャラクター名で検索" aria-label="候補検索" autofocus><label><input type="checkbox" id="gacha-picker-unused" checked> 未登録のみ</label><div class="toolbar"><span id="gacha-picker-count" role="status"></span>${button('このページを選択','gacha-picker-all','ghost mini')}${button('選択解除','gacha-picker-clear','ghost mini')}</div><div class="gacha-picker-list table-scroll"><table><thead><tr><th>選択</th><th>ID・名称</th><th>登録状況</th></tr></thead><tbody id="gacha-picker-rows"></tbody></table></div><div class="toolbar">${button('前へ','gacha-picker-prev','ghost mini')}<span id="gacha-picker-page" role="status"></span>${button('次へ','gacha-picker-next','ghost mini')}</div></div>`,()=>{addCandidates(rarity,[...chosen].map(String));return true;},'選択した候補を追加');
  const host=$('#modal-host'),find=id=>$('#'+id,host),action=id=>$(`[data-action=${id}]`,host);
  let visible=[];
  const updateCount=()=>{find('gacha-picker-count').textContent=`${chosen.size}件選択中`;action('submit').disabled=!chosen.size;};
  const renderPicker=()=>{
   const q=find('gacha-picker-search').value.trim().toLowerCase(),unused=find('gacha-picker-unused').checked;
   const matches=master.ids.filter(id=>(!unused||!assigned.has(id))&&`${id} ${master.names?.[String(id)]||''}`.toLowerCase().includes(q));
   const pages=Math.max(1,Math.ceil(matches.length/PICKER_PAGE_SIZE));page=Math.min(page,pages-1);
   visible=matches.slice(page*PICKER_PAGE_SIZE,(page+1)*PICKER_PAGE_SIZE);
   find('gacha-picker-rows').innerHTML=visible.length?visible.map(id=>`<tr><td><input type="checkbox" data-picker-id="${id}" aria-label="ID ${id} を選択" ${assigned.has(id)?'disabled':''} ${chosen.has(id)?'checked':''}></td><td>${id} ${esc(master.names?.[String(id)]||'')}</td><td>${assigned.get(id)||'未登録'}</td></tr>`).join(''):'<tr><td colspan="3">対象候補がありません。</td></tr>';
   find('gacha-picker-page').textContent=`${page+1}/${pages}ページ（${matches.length}件）`;
   action('gacha-picker-prev').disabled=page===0;action('gacha-picker-next').disabled=page===pages-1;
   action('gacha-picker-all').disabled=!visible.some(id=>!assigned.has(id));
   find('gacha-picker-rows').querySelectorAll('[data-picker-id]').forEach(box=>box.onchange=()=>{const id=Number(box.dataset.pickerId);if(box.checked)chosen.add(id);else chosen.delete(id);updateCount();});
   $('.gacha-picker-list',host).scrollTop=0;updateCount();
  };
  find('gacha-picker-search').oninput=find('gacha-picker-unused').onchange=()=>{page=0;renderPicker();};
  action('gacha-picker-prev').onclick=()=>{page--;renderPicker();};action('gacha-picker-next').onclick=()=>{page++;renderPicker();};
  action('gacha-picker-all').onclick=()=>{visible.filter(id=>!assigned.has(id)).forEach(id=>chosen.add(id));renderPicker();};
  action('gacha-picker-clear').onclick=()=>{chosen.clear();renderPicker();};renderPicker();
 }
 function render(){
  view.innerHTML=`<section class="editor-screen gacha-screen">${titleBar('ガチャ排出テーブル','',button('検証','gacha-validate','secondary')+button('JSONに保存','gacha-save','primary'))}
  <div class="panel gacha-panel"><div class="panel-heading"><h2>対象テーブル（常設 ID 0）</h2><span id="gacha-state" role="status"></span></div>
  <div class="toolbar"><label>種類 <select id="gacha-kind"><option value="rare">聖王石</option><option value="normal">騎士ポイント</option></select></label>${button('ファイルを再読込','gacha-reload','ghost mini')}</div>
  <p class="muted" id="gacha-file"></p><span id="gacha-save-message" role="status"></span>
  <div class="toolbar"><label for="gacha-master-path">Character Master CSV</label><input id="gacha-master-path" list="gacha-master-list" placeholder="out/data/character/...csv" style="flex:1;min-width:230px"><datalist id="gacha-master-list"></datalist>${button('CSVを読み込む','gacha-load-master','secondary mini')}</div>
  <div class="muted" id="gacha-master-state">保存前にCSVを読み込んでください。Character Masterにはレアリティ列がないため、振り分けは手動で行います。</div>
  <div class="toolbar"><label>候補検索 <input id="gacha-filter" placeholder="ID・キャラクター名"></label><span class="muted">一覧は各区分120件単位でページを切り替えられます。</span></div>
  <div class="gacha-rarities">${RARITIES.map(r=>`<section class="panel gacha-rarity"><h3>${r} <small id="gacha-count-${r}"></small></h3><div class="toolbar"><textarea id="gacha-add-${r}" rows="2" placeholder="CharacterIDを入力（カンマ・空白・改行区切り）" aria-label="${r}候補ID"></textarea>${button('候補追加','gacha-add','secondary mini',`data-rarity="${r}"`)}${button('CSVから選択','gacha-picker','ghost mini',`data-rarity="${r}"`)}</div><div class="gacha-pagination"><button type="button" class="btn ghost mini" data-gacha-prev="${r}">前へ</button><span id="gacha-page-${r}" role="status"></span><button type="button" class="btn ghost mini" data-gacha-next="${r}">次へ</button></div><div class="table-scroll gacha-list"><table><thead><tr><th>順</th><th>CharacterID</th><th>操作</th></tr></thead><tbody id="gacha-rows-${r}"></tbody></table></div></section>`).join('')}</div>
  <h2>排出確率（仕様固定・各配列内は均等抽選）</h2><div class="table-scroll" id="gacha-probabilities"></div>
  <p class="muted">聖王石: 1連5石、10連50石。騎士ポイント: 1連300、10連3,000。聖王石10連の10枠目のみSR以上確定です。候補順序は抽選結果へ影響するため保存時に変更しません。</p>

  </div></section>`;
  $('#gacha-kind').value=kind;
  $('#gacha-kind').onchange=e=>{
   if(busy){e.target.value=kind;notice('処理完了後にガチャ種別を切り替えてください。',true);return}
   const next=e.target.value;
   if(state.dirty && !confirm('未保存の変更を破棄してテーブルを切り替えますか？')){e.target.value=kind;return}
   e.target.value=kind;guarded(()=>open(next));
  };
  $('#gacha-filter').value=filter;
  $('#gacha-filter').oninput=e=>{filter=e.target.value.trim();resetPages();renderRows();document.querySelectorAll('.gacha-list').forEach(n=>n.scrollTop=0)};
  $('#gacha-master-path').value=masterPath;
  $('#gacha-master-path').oninput=e=>{const path=e.target.value.trim();if(path!==masterPath){master=null;masterPath=path;renderMasterStatus();}};
  $('[data-action=gacha-load-master]').onclick=()=>guarded(async epoch=>{
   const requested=$('#gacha-master-path').value.trim();
   const result=await api('/api/gacha/master',{path:requested});if(!currentRoute(epoch,'gacha')||$('#gacha-master-path')?.value.trim()!==requested)return;masterPath=requested;master=result;renderMasterStatus();renderRows();notice(`Character Master ${master.count}件を読み込みました。`);
  });
  $('[data-action=gacha-reload]').onclick=()=>{
   if(busy)return;
   if(state.dirty&&!confirm('未保存の変更を破棄して再読込しますか？'))return;
   guarded(()=>open());
  };
  $$('[data-action=gacha-picker]').forEach(b=>b.onclick=()=>{if(!busy)openPicker(b.dataset.rarity);});
  $$('[data-action=gacha-add]').forEach(b=>b.onclick=()=>attempt(()=>{
   const rarity=b.dataset.rarity,area=$(`#gacha-add-${rarity}`);
   const values=area.value.trim().split(/[\s,、，;]+/).filter(Boolean);
   if(busy)return;
   addCandidates(rarity,values);area.value='';
  }));
  $('[data-action=gacha-validate]').onclick=()=>guarded(async epoch=>{
   const result=await validate();if(!currentRoute(epoch,'gacha'))return;$('#gacha-save-message').textContent=`検証成功: 合計${result.total}件`;
  });
  $('[data-action=gacha-save]').onclick=()=>guarded(async epoch=>{
   const dataToSave=clone(table), masterAtSave=master;
   if(!masterAtSave)throw Error('Character Master CSVを読み込んでください。');
   const summary=await api('/api/gacha/validate',{table:dataToSave,master_path:masterAtSave.path,master_sha256:masterAtSave.sha256});
   if(!currentRoute(epoch,'gacha'))return;
   if(!confirm(`${kind==='rare'?'聖王石':'騎士ポイント'}ガチャ ID 0を${isExisting?'更新':'新規作成'}します。${summary.total}件の候補を保存しますか？`))return;
   const kindAtSave=kind, hashAtSave=sourceHash, ticket=generation;
   const result=await api('/api/gacha/save',{kind:kindAtSave,id:0,table:dataToSave,master_path:masterAtSave.path,master_sha256:masterAtSave.sha256,expected_sha256:hashAtSave});
   if(ticket!==generation||!currentRoute(epoch,'gacha'))return;
   sourceHash=result.sha256;isExisting=true;
   state.dirty=JSON.stringify(table)!==JSON.stringify(dataToSave)||master!==masterAtSave;
   updateHeader();
   $('#gacha-save-message').textContent=`保存しました: ${result.path}${result.backup?' / バックアップ: '+result.backup:''}${state.dirty?' / 保存後に変更した内容は未保存':''}`;
   notice('ガチャ排出テーブルを保存しました。');
  });
  updateHeader();updateSummary();renderRows();renderMasterStatus();renderSources();
 }
 function $$(selector){return view.querySelectorAll(selector)}
 async function validate(){
  if(!master)throw Error('Character Master CSVを読み込んでください。');
  return api('/api/gacha/validate',{table:clone(table),master_path:master.path,master_sha256:master.sha256});
 }
 function renderMasterStatus(){
  const host=$('#gacha-master-state');if(!host)return;
  host.textContent=master?`読み込み済み: ${master.count}件 / SHA-256: ${master.sha256.slice(0,16)}…`:
   'Character Master CSVを読み込んでください。候補はIDで指定し、CSVで実在確認します。';
 }
 function renderSources(){
  const list=$('#gacha-master-list');if(!list)return;
  list.innerHTML=files.map(f=>`<option value="${esc(f.path)}"></option>`).join('');
  const file=$('#gacha-file');if(file)file.textContent=`保存先: assets/gacha/gacha_${kind}_0.json（${isExisting?'既存':'未作成'}）`;
 }
 async function open(nextKind=kind){
  const ticket=++generation,epoch=routeEpoch;
  const result=await lockScreen(()=>api('/api/gacha/open',{kind:nextKind,id:0}));
  if(!result||ticket!==generation||!currentRoute(epoch,'gacha'))return;
  kind=nextKind;table=clone(result.table);sourceHash=result.sha256;isExisting=result.exists;
  state.dirty=false;filter='';resetPages();render();
 }
 async function start(){
  const epoch=routeEpoch;++generation;busy=true;resetPages();table=blank();sourceHash=null;isExisting=false;filter='';state.dirty=false;
  view.innerHTML='<div class="blank">ガチャ設定を読み込んでいます。</div>';
  try{
   const choices=await api('/api/gacha/master-files');
   if(!currentRoute(epoch,'gacha'))return;
   files=choices.files||[];
   if(!masterPath && files.length){masterPath=files[0].path;}
   await open();
   if(!currentRoute(epoch,'gacha'))return;
   if(masterPath){try{const requested=masterPath,result=await api('/api/gacha/master',{path:requested});if(!currentRoute(epoch,'gacha'))return;if(masterPath===requested)master=result;}catch{if(currentRoute(epoch,'gacha'))master=null;}}
   if(currentRoute(epoch,'gacha')){renderMasterStatus();renderRows();const input=$('#gacha-master-path');if(input)input.value=masterPath;renderSources();}
  }catch(error){if(currentRoute(epoch,'gacha')){notice(error.message,true);if(!$('#gacha-kind'))showInitialLoadFailure(error.message,start);}}finally{if(currentRoute(epoch,'gacha'))busy=false;}
 }
 return {start};
})();
