'use strict';
/* Character Master source CSV editor: exact 14-column integer-only schema. */
const CharacterMasterStudio = (() => {
 const COLS=Object.freeze(['ID','Attribute','BP','HP','Attack','Defence','Speed','Skill','UF','Tactics1','Tactics2','Characteristic','KnightSkill','SupportSkill']);
 const ATTR=Object.freeze(['斬','突','打','遠']);
 const SPEED=Object.freeze([...Array.from({length:9},(_,i)=>`SS${9-i}`),...['SS','S','A','B','C','D','E','F'].flatMap(v=>[`${v}+`,v,`${v}-`])]);
 const DEFAULT_PATH='out/data/character/character_master.csv';
 const STATS_FIELDS=Object.freeze([{key:'HP',index:3,max:0xffffffff},{key:'攻撃',index:4,max:65535},{key:'防御',index:5,max:65535},{key:'速度',index:6,max:32}]);
 let rows=[],path='',hash=null,selected=-1,query='',page=0,files=[],names={},revision=0,session=0,previewRevision=0,loading=false,statsVisible=false,statsMetric=0;

 // The table intentionally covers every editing row, not just the search results.
 // A row with an incomplete/out-of-range metric is skipped as a whole so that
 // all four statistics in a BP group use an identical sample population.
 function asStatInteger(value, limit){
  if(typeof value!=='number' && (typeof value!=='string'||!/^[0-9]+$/.test(value.trim())))return null;
  const number=Number(value);
  return Number.isSafeInteger(number)&&number>=0&&number<=limit?number:null;
 }
 function calculateStatistics(inputRows){
  const grouped=new Map();let excluded=0;
  for(const row of inputRows){
   if(!Array.isArray(row)||row.length!==COLS.length){excluded++;continue;}
   const bp=asStatInteger(row[2],99);
   const values=STATS_FIELDS.map(field=>asStatInteger(row[field.index],field.max));
   if(bp===null||values.some(value=>value===null)){excluded++;continue;}
   if(!grouped.has(bp))grouped.set(bp,STATS_FIELDS.map(()=>[]));
   const group=grouped.get(bp);
   values.forEach((value,index)=>group[index].push(value));
  }
  const groups=[...grouped].sort(([a],[b])=>a-b).map(([bp,lists])=>({
   bp,count:lists[0].length,
   fields:lists.map(list=>{
    list.sort((a,b)=>a-b);
    const count=list.length,mid=Math.floor(count/2);
    // Values are <= uint32 and rows <= 20,000, so totals fit in JS's exact integer range.
    return {mean:list.reduce((sum,n)=>sum+n,0)/count,
            median:count%2?list[mid]:(list[mid-1]+list[mid])/2,
            max:list[count-1],min:list[0]};
   })
  }));
  return {groups,excluded,included:inputRows.length-excluded};
 }
 // Display one metric at a time. BP and sample counts remain visible, so the
 // statistics can be read without a 18-column horizontal table.
 function selectStatisticsMetric(metric){
  if(!Number.isInteger(metric)||metric<0||metric>=STATS_FIELDS.length)return;
  statsMetric=metric;
  const content=$('#character-master-statistics-table');
  if(!content)return;
  content.querySelectorAll('[data-stat-field]').forEach(cell=>{
   cell.hidden=Number(cell.dataset.statField)!==metric;
  });
  const name=STATS_FIELDS[metric].key;
  const table=content.querySelector('table');
  if(table)table.setAttribute('aria-label',`BP別${name}統計`);
  const hint=$('#character-master-statistics-hint');
  if(hint)hint.textContent=metric===3
   ?'速度は内部レベルで集計します（SS9＝0、F-＝32）。数値が小さいほど高速です。'
   :'平均値・中央値は小数第2位まで表示します。';
  document.querySelectorAll('[data-action=character-stat-metric]').forEach(button=>{
   const active=Number(button.dataset.metric)===metric;
   button.setAttribute('aria-pressed',String(active));
   button.classList.toggle('active',active);
  });
 }
 function refreshStatistics(){
  const panel=$('#character-master-statistics');if(!panel)return;
  panel.hidden=!statsVisible;
  const toggle=$('[data-action=character-statistics]');
  if(toggle){toggle.textContent=statsVisible?'BP別統計を閉じる':'BP別統計を表示';toggle.setAttribute('aria-expanded',String(statsVisible));}
  if(!statsVisible)return;
  const {groups,excluded,included}=calculateStatistics(rows);
  $('#character-master-statistics-status').textContent=`${groups.length} BP区分 / 集計対象 ${included}件 / 除外 ${excluded}件`;
  const content=$('#character-master-statistics-table');
  if(!groups.length){content.innerHTML='<p class="muted">集計可能なキャラクターがありません。</p>';selectStatisticsMetric(statsMetric);return;}
  const decimal=value=>value.toFixed(2);
  const rank=value=>`${SPEED[value]} (${value})`;
  const labels=['平均','中央値','最大','最小'];
  content.innerHTML=`<table class="character-statistics-table" aria-label="BP別ステータス統計"><thead><tr><th scope="col">BP</th><th scope="col">件数</th>${STATS_FIELDS.map((field,index)=>labels.map(label=>`<th scope="col" data-stat-field="${index}">${label}</th>`).join('')).join('')}</tr></thead><tbody>${groups.map(group=>`<tr data-bp="${group.bp}"><th scope="row">${group.bp}</th><td>${group.count}</td>${group.fields.map((f,index)=>`<td data-stat-field="${index}" data-metric="${STATS_FIELDS[index].index}-mean">${decimal(f.mean)}</td><td data-stat-field="${index}" data-metric="${STATS_FIELDS[index].index}-median">${decimal(f.median)}</td><td data-stat-field="${index}" data-metric="${STATS_FIELDS[index].index}-max">${index===3?rank(f.max):f.max}</td><td data-stat-field="${index}" data-metric="${STATS_FIELDS[index].index}-min">${index===3?rank(f.min):f.min}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
  selectStatisticsMetric(statsMetric);
 }
 function label(row){return `${row[0]} ${names[String(row[0])]||''}`;}
 function setDirty(){revision++;state.dirty=true;showStatus();}
 function showStatus(){const node=$('#character-master-status');if(node)node.textContent=`${rows.length}件 / ${hash===null?'新規':'読込済み'} / ${state.dirty||hash===null?'未保存':'保存済み'}`;}
 function renderList(){
  const host=$('#character-master-records');if(!host)return;
  const indices=rows.map((r,i)=>i).filter(i=>label(rows[i]).toLowerCase().includes(query.toLowerCase()));
  const total=Math.max(1,Math.ceil(indices.length/MASTER_LIST_PAGE_SIZE));page=Math.min(page,total-1);
  const scrollTop=host.scrollTop,focused=host.contains(document.activeElement)?document.activeElement.dataset.characterIndex:null;
  host.innerHTML=indices.slice(page*MASTER_LIST_PAGE_SIZE,(page+1)*MASTER_LIST_PAGE_SIZE).map(i=>`<button type="button" class="character-row ${i===selected?'selected':''}" aria-pressed="${i===selected}" data-character-index="${i}" title="${esc(label(rows[i]))}"><span>${esc(String(rows[i][0]))}</span><small>${esc(names[String(rows[i][0])]||'')}</small></button>`).join('')||'<div class="blank">該当データはありません。</div>';
  host.scrollTop=scrollTop;if(focused!=null)host.querySelector(`[data-character-index="${focused}"]`)?.focus({preventScroll:true});
  host.querySelectorAll('[data-character-index]').forEach(b=>b.onclick=()=>selectRow(Number(b.dataset.characterIndex)));
  wireMasterListNavigation(host,indices,'data-character-index',(index,nextPage)=>{page=nextPage;selectRow(index);});
  $('#character-master-page').textContent=masterListPageLabel(page,indices.length);
  $('#character-master-prev').disabled=page===0;
  $('#character-master-next').disabled=page>=total-1;
 }
 function selectRow(index){selected=index;renderList();renderDetail();}
 const BASE_RADIX=10000,BP_RADIX=100000,MAX_CHARACTER_ID=9929999;
 function idParts(value){
  const id=asStatInteger(value,MAX_CHARACTER_ID);
  if(id===null)return null;
  const variant=Math.floor(id/BP_RADIX),flag=Math.floor(id/BASE_RADIX)%10,base=id%BASE_RADIX;
  return flag<=2&&base>=1000?{variant,flag,base}:null;
 }
 function idHint(item){
  const parts=idParts(item[0]);
  if(!parts)return '合成IDが不正です。種別0～2・基礎ID1000～9999が必要です。';
  return `BP違い識別 ${parts.variant} / ${['通常','神技','鬼謀'][parts.flag]} / 基礎ID ${parts.base}`+(parts.variant&&Number(item[2])!==parts.variant?'（BP列との不一致）':'');
 }
 function renderDetail(){
  const host=$('#character-master-detail');if(!host)return;
  if(selected<0||!rows[selected]){host.innerHTML='<div class="blank">左のCharacterIDを選択するか、新しい行を追加してください。</div>';return;}
  const item=rows[selected], idx=selected;
  host.innerHTML=`<div class="panel-heading"><h2>CharacterID: ${esc(item[0])}</h2>${button('この行を削除','character-delete','ghost mini')}</div><div class="character-fields">${COLS.map((key,i)=>{
    const value=item[i];
    if(i===1)return `<label>${key}<select data-character-field="${i}">${!ATTR.some((_,n)=>String(value)===String(n))?`<option value="${esc(value)}" selected>不正な値: ${esc(value)}</option>`:''}${ATTR.map((name,n)=>`<option value="${n}" ${String(value)===String(n)?'selected':''}>${esc(name)} (${n})</option>`).join('')}</select></label>`;
    if(i===6)return `<label>${key}<select data-character-field="${i}">${!SPEED.some((_,n)=>String(value)===String(n))?`<option value="${esc(value)}" selected>不正な値: ${esc(value)}</option>`:''}${SPEED.map((name,n)=>`<option value="${n}" ${String(value)===String(n)?'selected':''}>${esc(name)} (${n})</option>`).join('')}</select></label>`;
    return `<label>${key}<input type="text" inputmode="numeric" data-character-field="${i}" value="${esc(value)}"></label>`;
   }).join('')}</div><p id="character-id-hint" class="muted" role="status">${esc(idHint(item))}</p><details class="character-id-builder"><summary>合成IDを組み立てる</summary><div class="character-fields"><label>BP違い識別<input id="character-id-variant" inputmode="numeric" value="${idParts(item[0])?.variant??0}"></label><label>種別<select id="character-id-flag">${['通常','神技','鬼謀'].map((name,n)=>`<option value="${n}" ${idParts(item[0])?.flag===n?'selected':''}>${name}</option>`).join('')}</select></label><label>基礎ID<input id="character-id-base" inputmode="numeric" value="${idParts(item[0])?.base??''}"></label></div><button type="button" class="btn mini secondary" id="character-id-apply">IDへ反映（BP違い識別が非0ならBPも更新）</button></details><p class="muted">Skill＝Skill1、UF＝Skill2。両方0（Skill未所持）も有効です。Characteristic等の原本値は変更せず保持します。</p><h3>キャラクター素材プレビュー</h3><div id="character-master-preview" role="status">素材を確認中です。</div>`;
  host.querySelectorAll('[data-character-field]').forEach(field=>field.oninput=()=>{
    if(selected!==idx)return;
    const column=Number(field.dataset.characterField), raw=field.value;
    // Keep invalid intermediate input (including blanks) until validation; never silently coerce to zero.
    item[column]=raw;
    setDirty();
    if(column>=2&&column<=6)refreshStatistics();
    if(column===0||column===2)host.querySelector('#character-id-hint').textContent=idHint(item);
    if(column===0){host.querySelector('h2').textContent=`CharacterID: ${raw}`;renderList();drawPreview(idx);}
  });
  host.querySelector('#character-id-apply').onclick=()=>{
   const variant=asStatInteger(host.querySelector('#character-id-variant').value,99),flag=asStatInteger(host.querySelector('#character-id-flag').value,2),base=asStatInteger(host.querySelector('#character-id-base').value,9999);
   if(variant===null||flag===null||base===null||base<1000){notice('合成IDの各項目を確認してください。',true);return;}
   const candidate=variant*BP_RADIX+flag*BASE_RADIX+base;
   if(rows.some((row,i)=>i!==idx&&Number(row[0])===candidate)){notice('同じCharacterIDが既に登録されています。',true);return;}
   item[0]=candidate;if(variant!==0)item[2]=variant;
   setDirty();renderList();renderDetail();refreshStatistics();
  };
  $('[data-action=character-delete]').onclick=()=>{
    if(!confirm(`CharacterID ${item[0]} を削除しますか？`))return;
    rows.splice(idx,1);selected=Math.min(idx,rows.length-1);setDirty();renderList();renderDetail();refreshStatistics();
  };
  drawPreview(idx);
 }
 async function drawPreview(index){
  const target=$('#character-master-preview');if(!target||index!==selected)return;
  const ticket=++previewRevision, id=String(rows[index][0]);
  if(!/^(?:0|[1-9][0-9]*)$/.test(id)){target.textContent='整数のCharacterIDを入力してください。';return;}
  target.textContent='素材を読み込んでいます。';
  try{
   const result=await api('/api/character-master/preview',{id});
   if(ticket!==previewRevision||index!==selected||!target.isConnected)return;
   if(result.kind==='missing'){target.textContent=result.message;return;}
   const pathText=esc(result.path);
   if(result.kind==='plist'){
    target.innerHTML=`<p class="muted">${pathText} / ${result.frame_count} Sprite</p><label>Sprite <select id="character-sprite-select">${result.frames.map(n=>`<option value="${esc(n)}">${esc(n)}</option>`).join('')}</select></label><div class="character-preview-frame"><img id="character-preview-image" alt="plistのスプライト"></div>`;
    const chooser=$('#character-sprite-select');let paintId=0;
    const paint=async()=>{
     const current=++paintId;
     const frame=chooser.value, img=$('#character-preview-image');if(!img)return;
     try{const uri=await bridgeImage(frame?`/api/atlas/sprite?path=${encodeURIComponent(result.path)}&name=${encodeURIComponent(frame)}`:`/api/atlas/texture?path=${encodeURIComponent(result.path)}`);if(img.isConnected&&current===paintId)img.src=uri;}catch(e){if(img.isConnected&&current===paintId)target.textContent=e.message;}
    };
    chooser.onchange=paint;void paint();
   }else if(result.kind==='motion'){
    const rigs=Object.keys(result.armatures||{});
    target.innerHTML=`<p class="muted">CharacterID: ${esc(id)} / charaNo: ${esc(result.charaNo)}<br>使用素材: ${pathText}</p><label>アーマチュア <select id="character-preview-rig">${rigs.map(name=>`<option value="${esc(name)}">${esc(name)}</option>`).join('')}</select></label><label>モーション <select id="character-preview-motion"></select></label><div class="character-preview-frame"><img id="character-preview-image" alt="ExportJsonのキャラクターモーション"></div>`;
    const rigSelect=$('#character-preview-rig'),motionSelect=$('#character-preview-motion');
    let paintId=0;
    const paint=async()=>{
     const paintTicket=++paintId,rig=rigSelect.value,motion=motionSelect.value;
     if(!rig||!motion){target.insertAdjacentHTML('beforeend','<p>表示可能なモーションがありません。</p>');return;}
     try{const uri=await bridgeImage(`/api/viewer/frame?path=${encodeURIComponent(result.path)}&armature=${encodeURIComponent(rig)}&motion=${encodeURIComponent(motion)}&frame=0`);
      if(ticket===previewRevision&&index===selected&&paintTicket===paintId&&target.isConnected){const img=$('#character-preview-image');if(img)img.src=uri;}
     }catch(e){if(ticket===previewRevision&&paintTicket===paintId&&target.isConnected)target.insertAdjacentHTML('beforeend',`<p class="notice">${esc(e.message)}</p>`);}
    };
    const updateMotion=()=>{motionSelect.innerHTML=Object.keys(result.armatures?.[rigSelect.value]||{}).map(name=>`<option value="${esc(name)}">${esc(name)}</option>`).join('');void paint();};
    rigSelect.onchange=updateMotion;motionSelect.onchange=()=>void paint();updateMotion();
   }
  }catch(e){if(ticket===previewRevision&&target.isConnected)target.textContent=`プレビューを読み込めません: ${e.message}`;}
 }
 function render(){
  view.innerHTML=`<section class="editor-screen character-master-screen">${titleBar('キャラクターマスター編集','')}
   <div class="panel"><div class="toolbar"><label for="character-master-path">CSVパス</label><input id="character-master-path" list="character-master-paths" placeholder="out/data/character/配下のCSVを指定" style="flex:1;min-width:220px"><datalist id="character-master-paths"></datalist>${button('CSVを読み込む','character-open','secondary')}${button('新規CSV','character-new','ghost')}${hash!==null&&!path.startsWith('out/data/character/')?button('旧CSVをoutへ複製','character-copy-out','secondary'):''}</div>
   <div class="actions">${button('行を追加','character-add','secondary')}${button('検証','character-validate','secondary')}${button('CSVを保存','character-save','primary')}${button('BP別統計を表示','character-statistics','secondary','aria-expanded="false" aria-controls="character-master-statistics"')}<span id="character-master-status" role="status"></span></div>
   <section id="character-master-statistics" class="character-statistics" aria-label="BP別統計" hidden><h2>BP別ステータス統計</h2><p id="character-master-statistics-status" role="status"></p><div class="character-statistics-metrics" role="group" aria-label="表示するステータス">${STATS_FIELDS.map((field,index)=>`<button type="button" data-action="character-stat-metric" data-metric="${index}" aria-pressed="${index===statsMetric}">${field.key}</button>`).join('')}</div><p id="character-master-statistics-hint" class="muted"></p><div id="character-master-statistics-table" class="character-statistics-scroll" tabindex="0" aria-label="BP別統計表。必要に応じて横方向へスクロールできます"></div><p class="character-statistics-footnote muted">検索結果に関係なく編集中の全行を集計します。BP・ステータス値が未入力または範囲外の行は除外します。</p></section>
   <p class="muted">正式な14列のみ保存します。保存時はSkill Master（out/data/skill/skill_master.csv）でSkill/UFを、Tactics Masterで非ゼロのTactics1/2を照合します（0～65535）。既存ファイルは更新前にバックアップします。旧配置CSVは読み込み専用です。</p>
   <div class="character-layout"><div class="character-sidebar"><div class="master-list-controls"><input id="character-master-search" type="search" placeholder="CharacterID / 名前で検索" aria-label="キャラクター検索"><div class="toolbar master-list-pagination"><button id="character-master-prev" class="btn ghost mini" type="button">前へ</button><span id="character-master-page" role="status"></span><button id="character-master-next" class="btn ghost mini" type="button">次へ</button></div></div><div id="character-master-records" class="character-records"></div></div><div id="character-master-detail" class="character-detail"></div></div></div></section>`;
  $('#character-master-path').value=path;
  $('#character-master-paths').innerHTML=files.map(f=>`<option value="${esc(f.path)}"></option>`).join('');
  $('[data-action=character-statistics]').onclick=()=>{statsVisible=!statsVisible;refreshStatistics();};
  document.querySelectorAll('[data-action=character-stat-metric]').forEach(button=>{button.onclick=()=>selectStatisticsMetric(Number(button.dataset.metric));});
  $('#character-master-search').value=query;
  $('#character-master-search').oninput=e=>{query=e.target.value.trim();page=0;renderList();resetMasterListScroll($('#character-master-records'));};
  $('#character-master-prev').onclick=()=>{page=Math.max(0,page-1);renderList();resetMasterListScroll($('#character-master-records'));};
  $('#character-master-next').onclick=()=>{page++;renderList();resetMasterListScroll($('#character-master-records'));};
  $('[data-action=character-open]').onclick=()=>attempt(async()=>{
   if(loading)return;
   if(state.dirty&&!confirm('未保存の変更を破棄してCSVを読み込みますか？'))return;
   const taskSession=session,epoch=routeEpoch;loading=true;try{
    const input=$('#character-master-path').value.trim();
    const result=await lockScreen(()=>api('/api/character-master/open',{path:input}));
    if(taskSession!==session||!currentRoute(epoch,'character')||!result)return;
    path=result.path;hash=result.sha256;rows=result.rows;names=result.names||{};selected=rows.length?0:-1;query='';page=0;state.dirty=false;revision++;render();if(result.issues?.length)showCsvDiagnostics(result.issues.join('\n'));
   }finally{if(taskSession===session)loading=false;}
  });
  const copyOld=$('[data-action=character-copy-out]');
  if(copyOld)copyOld.onclick=()=>{
   if(loading)return;
   path='out/data/character/'+path.split('/').pop();hash=null;state.dirty=true;render();
   notice('旧CSVの編集内容を保持しました。新しい保存先を確認してCSVを保存してください。');
  };
  $('[data-action=character-new]').onclick=()=>{
   if(loading)return;
   if(state.dirty&&!confirm('未保存の変更を破棄して新規作成しますか？'))return;
   path=$('#character-master-path').value.trim();hash=null;rows=[];names={};selected=-1;page=0;query='';state.dirty=true;revision++;render();
  };
  $('[data-action=character-add]').onclick=()=>{
   const known=new Set(rows.map(r=>Number(r[0])));let candidate=1001;
   while(known.has(candidate)&&candidate<9999)candidate++;
   if(known.has(candidate)){notice('通常の基礎IDに空きがありません。既存行のIDを確認してください。',true);return;}
   rows.push([candidate,0,0,1,0,0,0,0,0,0,0,0,0,0]);
   query='';$('#character-master-search').value='';page=Math.floor((rows.length-1)/MASTER_LIST_PAGE_SIZE);setDirty();selectRow(rows.length-1);revealMasterListRow($('#character-master-records'),$('[data-character-index="'+selected+'"]'));refreshStatistics();
  };
  $('[data-action=character-validate]').onclick=()=>attempt(async()=>{
   if(loading)return;
   const before=revision,taskSession=session;const result=await api('/api/character-master/validate',{rows:clone(rows)});
   if(taskSession!==session||state.route!=='character')return;if(before!==revision){notice('検証中に編集内容が変更されました。再検証してください。',true);return;}
   notice(`検証成功: ${result.count}件。${(result.warnings||[]).join(' ')}`);
  });
  $('[data-action=character-save]').onclick=()=>attempt(async()=>{
   if(loading)return;
   const dest=$('#character-master-path').value.trim();
   if(dest!==path && hash!==null)throw Error('既存CSVの保存先パスを変更した場合は、新規CSVとして作成してください。');
   const snapshot=clone(rows),currentHash=hash,changedRev=revision,taskSession=session,epoch=routeEpoch;
   loading=true;try{
   await api('/api/character-master/validate',{rows:snapshot});
   if(taskSession!==session||!currentRoute(epoch,'character'))return;
   if(!confirm(`${dest} に ${snapshot.length}件のCharacter Masterを保存しますか？`))return;
    const saved=await api('/api/character-master/save',{path:dest,rows:snapshot,expected_sha256:currentHash});
    if(taskSession!==session||!currentRoute(epoch,'character'))return;
    hash=saved.sha256;path=dest;
    state.dirty=JSON.stringify(rows)!==JSON.stringify(snapshot)||revision!==changedRev;
    showStatus();notice(`CSVを保存しました: ${saved.path}${saved.backup?' / バックアップ: '+saved.backup:''}`);
   }finally{if(taskSession===session)loading=false;}
  });
  showStatus();renderList();renderDetail();refreshStatistics();
 }
 async function start(){
  const taskSession=++session;loading=false;previewRevision++;files=[];
  path=DEFAULT_PATH;hash=null;rows=[];names={};selected=-1;page=0;query='';revision++;statsVisible=false;statsMetric=0;state.dirty=false;render();
  try{const result=await api('/api/character-master/files');if(taskSession===session&&state.route==='character'){files=result.files||[];$('#character-master-paths').innerHTML=files.map(f=>`<option value="${esc(f.path)}"></option>`).join('');}}catch(e){notice(e.message,true);}
 }
 return {start};
})();
