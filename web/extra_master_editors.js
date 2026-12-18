'use strict';
/* Skill / Ability / Tactics / Offline Item source CSV editors. No implicit runtime conversion. */
const MasterCsvStudio = (() => {
 const TITLES={skill:'スキルマスター',ability:'Abilityマスター',tactics:'タクティクスマスター',offline_item:'オフラインアイテムマスター'};
 let kind='',schema=null,rows=[],path='',expectedHash=null,files=[],selected=-1,search='',page=0,loading=false,revision=0,session=0,descriptionPreview=null,descriptionPage=0,descriptionFilter='all';
 let csvDirty=false,dictionaryVisible=false,dictionaryEditing=[],dictionaryHash=null,dictionaryDirty=false,dictionaryPage=0,dictionarySaving=false;
 const fieldKeys=()=>schema?.columns||[];
 const active=()=>state.route===kind+'master';
 const isOfflineItem=()=>kind==='offline_item';
 function markDirty(){revision++;csvDirty=true;state.dirty=true;descriptionPreview=null;const pane=$('#master-desc-preview');if(pane)pane.innerHTML='';updateStatus();}
 function updateStatus(){const target=$('#master-csv-status');if(target)target.textContent=`${rows.length}件 / ${csvDirty?'未保存':'保存済み'}${loading?' / 処理中':''}`;}
 function optionsFor(column){
   if(kind==='skill'&&['MainEffect','SubEffect'].includes(column))return schema.choices[column]||[];
   if(kind==='ability'&&['Effect','Condition','Attribute'].includes(column))return schema.choices[column]||[];
   if(kind==='skill'&&['MainEffectLevel','SubEffectLevel'].includes(column))return Array.from({length:9},(_,i)=>String(i));
   if(kind==='skill'&&column==='ProbabilityLevel')return Array.from({length:6},(_,i)=>String(i));
   if(kind==='ability'&&column==='EffectLevel')return Array.from({length:8},(_,i)=>String(i));
   if(kind==='tactics'&&['LimitType','Talent'].includes(column))return schema.choices[column]||[];
   return null;
 }
 function displayName(row){return isOfflineItem()&&row[0]&&!String(row[1]||'').trim()?`Item #${row[0]}`:row[1]||row[3]||'';}
 function rowName(row){return `${row[0]||'(ID未設定)'} ${displayName(row)} ${row[3]||''}`;}
 function renderList(){
  const target=$('#master-csv-list');if(!target)return;
  const indices=rows.map((_,i)=>i).filter(i=>rows[i].some(v=>v.toLowerCase().includes(search.toLowerCase()))||(isOfflineItem()&&displayName(rows[i]).toLowerCase().includes(search.toLowerCase())));
  const maxPage=Math.max(0,Math.ceil(indices.length/MASTER_LIST_PAGE_SIZE)-1);page=Math.min(page,maxPage);
  const scrollTop=target.scrollTop,focused=target.contains(document.activeElement)?document.activeElement.dataset.masterIndex:null;
  target.innerHTML=indices.slice(page*MASTER_LIST_PAGE_SIZE,(page+1)*MASTER_LIST_PAGE_SIZE).map(i=>
    `<button type="button" class="character-row ${i===selected?'selected':''}" aria-pressed="${i===selected}" data-master-index="${i}" title="${esc(rowName(rows[i]))}"><span>${esc(rows[i][0]||'?')}</span><small>${esc(displayName(rows[i]))}</small></button>`).join('')||'<div class="blank">該当する行がありません。</div>';
  target.scrollTop=scrollTop;if(focused!=null)target.querySelector(`[data-master-index="${focused}"]`)?.focus({preventScroll:true});
  target.querySelectorAll('[data-master-index]').forEach(btn=>btn.onclick=()=>{selected=Number(btn.dataset.masterIndex);renderList();renderDetail();});
  wireMasterListNavigation(target,indices,'data-master-index',(index,nextPage)=>{page=nextPage;selected=index;renderList();renderDetail();});
  $('#master-csv-page').textContent=masterListPageLabel(page,indices.length);
  $('#master-csv-prev').disabled=page===0;$('#master-csv-next').disabled=page===maxPage;
 }
 function inputFor(key,value,index){
  const choices=optionsFor(key),isSub=kind==='skill'&&key==='SubEffect';
  if(choices&&!isSub){
   const values=[...choices];if(!values.includes(value))values.unshift(value);
   return `<select data-master-col="${index}">${values.map(v=>`<option value="${esc(v)}" ${v===value?'selected':''}>${esc(key.endsWith('Level')&&v==='0'?'0（未検出）':v||'（空欄）')}${kind==='ability'&&key==='Attribute'?(v===''?'（全属性）':`：${['斬','突','打','遠'][Number(v)]||'不正'}`):''}</option>`).join('')}</select>`;
  }
  if(key==='Description')return `<textarea rows="${isOfflineItem()?6:3}" data-master-col="${index}">\n${esc(value)}</textarea>`;
  if(kind==='tactics'&&['Target','Effect','EffectLevel'].includes(key))return `<input type="text" autocomplete="off" data-master-col="${index}" value="${esc(value)}" title="複合値は | で位置を対応させます。未検出は0です。"><small>${key==='EffectLevel'?'0=未検出、1～7（確率系は1～5）。':'複合値は | 区切りです。下の追加操作も利用できます。'}</small>`;
  const control=`<input type="text" autocomplete="off" data-master-col="${index}" value="${esc(value)}"${isOfflineItem()&&key==='ID'?' inputmode="numeric" aria-describedby="offline-item-id-help"':''}>`;
  if(isOfflineItem()&&key==='ID')return `${control}<small id="offline-item-id-help">1～4294967295（先頭ゼロ不可）</small>`;
  if(isSub)return `${control}<div class="master-inline"><select data-sub-choice aria-label="追加効果を追加"><option value="">効果を選択</option>${choices.map(c=>`<option value="${esc(c)}">${esc(c)}</option>`).join('')}</select><button type="button" class="btn secondary mini" data-add-sub>追加</button><button type="button" class="btn ghost mini" data-clear-sub>消去</button></div><small>複数指定時は + で連結し、順序を保持します。</small>`;
  return control;
 }
 async function previewForDescriptions(kindAtStart, snapshot, indices, dictionaryHash) {
  const results=await api('/api/master-csv/description-preview',{kind:kindAtStart,
   rows:indices.map(index=>snapshot[index]),dictionary_sha256:dictionaryHash});
  return indices.map((index,position)=>({index,result:results[position]}));
 }
 function renderDescriptionPreview() {
  const pane=$('#master-desc-preview');if(!pane)return;
  if(!descriptionPreview){pane.innerHTML='';return;}
  const entries=descriptionPreview.entries;
  const eligible=entries.filter(x=>x.result.safe && x.result.changes.length);
  const unchanged=entries.filter(x=>x.result.safe && !x.result.changes.length).length;
  const review=entries.filter(x=>!x.result.safe);
  const cautions=entries.filter(x=>x.result.warnings.length).length;
  const summary=`解析対象${entries.length}件 / 適用候補${eligible.length}件 / 変更なし${unchanged}件 / 要確認${review.length}件 / 注意あり${cautions}件`;
  const filtered=entries.filter(x=>descriptionFilter==='all' || (descriptionFilter==='issues' ? x.result.warnings.length : x.result.safe && x.result.changes.length));
  const maxPage=Math.max(0,Math.ceil(filtered.length/30)-1);descriptionPage=Math.min(descriptionPage,maxPage);
  const visible=filtered.slice(descriptionPage*30,(descriptionPage+1)*30);
  const head='<tr><th>ID</th><th>説明文</th><th>生成列</th><th>解析結果</th><th>状態</th></tr>';
  const detail=visible.map(({index,result})=>{
   const before=rows[index];
   const cells=result.columns.map((column,pos)=>`${schema.columns[column]}: ${before[column]||'（空欄）'} → ${result.proposed[column]||'（空欄）'}`).join(' / ');
   return `<tr><td>${esc(before[0])}</td><td>${esc(before[2])}</td><td>${esc(cells)}</td><td>${esc(JSON.stringify(result.raw))}</td><td>${esc(result.warnings.join(' / ')||'適用可能')}</td></tr>`;
  }).join('');
  pane.innerHTML=`<div class="panel"><strong>説明文からの解析結果</strong><p>${esc(summary)}</p>
   <p class="muted">段階値はGAS・CSVとも1始まりです（0=未検出）。Tacticsの推定SELFは要確認です。AbilityではAttributeを変更しません。</p>
   <div class="toolbar"><label for="master-desc-filter">表示対象</label><select id="master-desc-filter"><option value="all" ${descriptionFilter==='all'?'selected':''}>全件</option><option value="issues" ${descriptionFilter==='issues'?'selected':''}>注意・要確認</option><option value="changes" ${descriptionFilter==='changes'?'selected':''}>適用候補</option></select><button type="button" id="master-desc-prev" class="btn ghost mini" ${descriptionPage===0?'disabled':''}>前へ</button><span>${descriptionPage+1}/${maxPage+1}（${filtered.length}件）</span><button type="button" id="master-desc-next" class="btn ghost mini" ${descriptionPage===maxPage?'disabled':''}>次へ</button></div>
   <div class="master-desc-scroll"><table><thead>${head}</thead><tbody>${detail}</tbody></table></div>
   <div class="actions">${button(`適用可能な${eligible.length}件を編集内容へ反映`,'master-desc-apply','secondary',eligible.length?'':'disabled')}${button('解析結果を閉じる','master-desc-close','ghost')}</div></div>`;
  $('#master-desc-filter',pane).onchange=event=>{descriptionFilter=event.target.value;descriptionPage=0;renderDescriptionPreview();};
  $('#master-desc-prev',pane).onclick=()=>{descriptionPage=Math.max(0,descriptionPage-1);renderDescriptionPreview();};
  $('#master-desc-next',pane).onclick=()=>{descriptionPage++;renderDescriptionPreview();};
  const apply=$('[data-action=master-desc-apply]',pane);
  if(apply)apply.onclick=()=>{
   if(!descriptionPreview || descriptionPreview.revision!==revision || descriptionPreview.session!==session || !active()){
    notice('説明文または編集内容が変更されています。再解析してください。',true);return;
   }
   if(!confirm(`${eligible.length}行の生成値を編集中のデータへ適用しますか？（既存値を置き換えます。CSV保存は別途必要です）`))return;
   for(const {index,result} of eligible){rows[index]=result.proposed.slice();}
   markDirty();renderList();renderDetail();notice(`${eligible.length}行へ反映しました。CSV保存前に検証してください。`);
  };
  $('[data-action=master-desc-close]',pane).onclick=()=>{descriptionPreview=null;pane.innerHTML='';};
 }
 async function showDescriptionPreview(scope) {
  if(loading || !schema || !['skill','ability','tactics'].includes(kind))return;
  if(scope==='selected' && (selected<0 || !rows[selected])){notice('行を選択してください。',true);return;}
  const taskSession=session, startRevision=revision, targetKind=kind, dictionaryHash=schema.dictionary_sha256;
  const snapshot=clone(rows), indices=scope==='selected'?[selected]:snapshot.map((_,i)=>i);
  loading=true;updateStatus();
  try{
   const entries=[];
   for(let start=0;start<indices.length;start+=200){
    if(session!==taskSession || revision!==startRevision || !active())return;
    entries.push(...await previewForDescriptions(targetKind,snapshot,indices.slice(start,start+200),dictionaryHash));
   }
   if(session!==taskSession || revision!==startRevision || !active())return;
   descriptionPage=0;descriptionFilter='all';descriptionPreview={entries,revision:startRevision,session:taskSession};renderDescriptionPreview();
  }finally{if(taskSession===session&&active()){loading=false;updateStatus();}}
 }
 function markDictionaryDirty(){
  dictionaryDirty=true;state.dirty=true;revision++;descriptionPreview=null;
  const preview=$('#master-desc-preview');if(preview)preview.innerHTML='';
  const info=$('#master-effect-status');if(info)info.textContent='辞書に未保存の変更があります。保存後に解析へ反映されます。';
 }
 function dictionaryDefaultRow(){
  const names=kind==='skill'?['MainEffect','SubEffect','MainEffectLevel','SubEffectLevel','ProbabilityLevel']:
    kind==='ability'?['Effect','Condition','EffectLevel']:
    ['Target','LimitType','Limit','Effect','EffectLevel','Talent'];
  const values={};names.forEach(name=>{values[name]=name.endsWith('Level')||name==='Talent'||name==='Limit'?'0':name==='Target'?'SELF':'';});
  return {phrase:'',values,level_kind:'strength'};
 }
 function renderEffectDictionary(){
  const target=$('#master-effects-host');if(!target)return;
  if(!dictionaryVisible){target.innerHTML='';return;}
  const entries=dictionaryEditing;
  dictionaryPage=Math.min(dictionaryPage,Math.max(0,Math.ceil(entries.length/15)-1));
  const first=dictionaryPage*15;
  const pageItems=entries.slice(first,first+15);
  const controls=pageItems.map((rule,j)=>{
   const index=first+j;
   return `<fieldset class="master-effect-entry"><legend>規則 ${index+1}</legend>
     <label>効果説明文（全文一致。{power}・{power2}・{probability}で段階を取得）<input data-rule-index="${index}" data-rule-phrase value="${esc(rule.phrase)}" autocomplete="off"></label>
     <div class="master-effect-fields">${Object.keys(rule.values).map(key=>`<label>${esc(key)}<input data-rule-index="${index}" data-rule-field="${esc(key)}" value="${esc(rule.values[key])}" autocomplete="off"></label>`).join('')}</div>
     ${kind==='tactics'?`<label>Effectごとの段階種別（strength=0～7、chance=0～5、control=0のみ。複数効果は | 区切り）<input data-rule-index="${index}" data-rule-level-kind value="${esc(rule.level_kind)}" autocomplete="off" placeholder="strength|chance"></label>`:''}
     <div class="actions"><button type="button" class="btn ghost mini" data-rule-move="up" data-rule-index="${index}" ${index===0?'disabled':''}>上へ</button><button type="button" class="btn ghost mini" data-rule-move="down" data-rule-index="${index}" ${index===entries.length-1?'disabled':''}>下へ</button>
     <button type="button" class="btn ghost mini" data-rule-delete="${index}">この規則を削除</button></div>
    </fieldset>`;
  }).join('');
  const lastPage=Math.max(0,Math.ceil(entries.length/15)-1);
  target.innerHTML=`<div class="panel master-effect-panel"><h3>説明文・効果コード辞書（${entries.length}件）</h3>
   <p class="muted">この辞書の規則は既存GASの解析より優先されます。説明文は完全一致です。新規の効果コードも辞書保存後、マスターCSVの検証候補として追加されます。ゲーム側の実行処理は追加しません。</p>
   <p class="muted">例：説明文「新効果が上昇[{power}]」、効果段階「{power}」なら、[大]を3として解析します。確率段階には「{probability}」を指定します。</p>
   <div class="actions">${button('規則を追加','effect-add','secondary mini')}${button('選択行から規則を作成','effect-from-row','secondary mini')}${button('辞書を再読込','effect-reload','ghost mini')}${button('辞書を保存','effect-save','primary mini')}<span id="master-effect-status" role="status">${dictionaryDirty?'辞書に未保存の変更があります。':'辞書は保存済みです。'} 保存先：out/config/master_effect_dictionary.json</span></div>
   <div class="master-effect-list">${controls||'<p class="muted">辞書は空です。既存GASの解析規則がそのまま使用されます。</p>'}</div>
   <div class="actions"><button type="button" class="btn ghost mini" data-effect-page="prev" ${dictionaryPage===0?'disabled':''}>前へ</button><span>${dictionaryPage+1}/${lastPage+1}</span><button type="button" class="btn ghost mini" data-effect-page="next" ${dictionaryPage>=lastPage?'disabled':''}>次へ</button></div>
   </div>`;
  target.querySelectorAll('[data-rule-phrase]').forEach(input=>input.oninput=()=>{
   dictionaryEditing[Number(input.dataset.ruleIndex)].phrase=input.value;markDictionaryDirty();
  });
  target.querySelectorAll('[data-rule-field]').forEach(input=>input.oninput=()=>{
   dictionaryEditing[Number(input.dataset.ruleIndex)].values[input.dataset.ruleField]=input.value;markDictionaryDirty();
  });
  target.querySelectorAll('[data-rule-level-kind]').forEach(input=>input.oninput=()=>{
   dictionaryEditing[Number(input.dataset.ruleIndex)].level_kind=input.value;markDictionaryDirty();
  });
  target.querySelectorAll('[data-rule-move]').forEach(btn=>btn.onclick=()=>{
   const index=Number(btn.dataset.ruleIndex), next=index+(btn.dataset.ruleMove==='up'?-1:1);
   if(next<0||next>=entries.length)return;
   [dictionaryEditing[index],dictionaryEditing[next]]=[dictionaryEditing[next],dictionaryEditing[index]];
   dictionaryPage=Math.floor(next/15);markDictionaryDirty();renderEffectDictionary();
  });
  target.querySelectorAll('[data-rule-delete]').forEach(btn=>btn.onclick=()=>{
   if(!confirm('この効果辞書の規則を削除しますか？ このコードを参照する既存CSVは、削除後に再検証が必要になる場合があります。'))return;
   dictionaryEditing.splice(Number(btn.dataset.ruleDelete),1);markDictionaryDirty();renderEffectDictionary();
  });
  target.querySelectorAll('[data-effect-page]').forEach(btn=>btn.onclick=()=>{
   dictionaryPage+=btn.dataset.effectPage==='next'?1:-1;renderEffectDictionary();
  });
  $('[data-action=effect-add]',target).onclick=()=>{
   dictionaryEditing.push(dictionaryDefaultRow());dictionaryPage=Math.floor((dictionaryEditing.length-1)/15);
   markDictionaryDirty();renderEffectDictionary();
  };
  $('[data-action=effect-from-row]',target).onclick=()=>{
   if(selected<0||!rows[selected]){notice('マスター行を選択してください。',true);return;}
   const chosen=rows[selected],fields=Object.keys(dictionaryDefaultRow().values);
   if(!chosen[2].trim()){notice('説明文が空欄です。',true);return;}
   const rule=dictionaryDefaultRow();rule.phrase=chosen[2];
   fields.forEach(name=>{const column=schema.columns.indexOf(name);rule.values[name]=chosen[column];});
   if(dictionaryEditing.some(entry=>entry.phrase.normalize('NFKC').replace(/\s+/g,'')===rule.phrase.normalize('NFKC').replace(/\s+/g,''))){notice('この説明文はすでに辞書に登録されています。',true);return;}
   dictionaryEditing.push(rule);dictionaryPage=Math.floor((dictionaryEditing.length-1)/15);
   markDictionaryDirty();renderEffectDictionary();
  };
  $('[data-action=effect-reload]',target).onclick=()=>attempt(async()=>{
   if(dictionaryDirty&&!confirm('未保存の辞書変更を破棄して再読込しますか？'))return;
   const taskSession=session, taskKind=kind;
   const result=await api('/api/master-effects/open',{kind:taskKind});
   if(taskSession!==session||!active())return;
   dictionaryEditing=clone(result.rules);dictionaryHash=result.sha256;
   dictionaryDirty=false;state.dirty=csvDirty;dictionaryPage=0;revision++;descriptionPreview=null;
   renderEffectDictionary();
  });
  $('[data-action=effect-save]',target).onclick=()=>attempt(async()=>{
   if(dictionarySaving||loading)return;
   const taskSession=session,taskKind=kind, snapshot=clone(dictionaryEditing),startRevision=revision;
   if(!confirm(`${taskKind}の効果辞書 ${snapshot.length}件を保存しますか？`))return;
   dictionarySaving=true;
   try{
    const saved=await api('/api/master-effects/save',{kind:taskKind,rules:snapshot,expected_sha256:dictionaryHash});
    if(taskSession!==session||!active())return;
    dictionaryHash=saved.sha256;
    const updated=await api('/api/master-csv/schema',{kind:taskKind});
    if(taskSession!==session||!active())return;
    schema=updated;
    dictionaryDirty=startRevision!==revision||JSON.stringify(dictionaryEditing)!==JSON.stringify(snapshot);
    state.dirty=csvDirty||dictionaryDirty;
    descriptionPreview=null;
    renderEffectDictionary();renderDetail();
    notice(`効果辞書を保存しました: ${saved.path}${saved.backup?' / 旧版バックアップあり':''}`);
   }finally{dictionarySaving=false;}
  });
 }
 function renderDetail(){
  const target=$('#master-csv-detail');if(!target)return;
  if(selected<0||!rows[selected]){target.innerHTML='<p>左の一覧で行を選択するか、「行を追加」を押してください。</p>';return;}
  const index=selected,row=rows[index];
  const extras=kind==='tactics'?`<fieldset><legend>複合効果を追加（Target / Effect / EffectLevel）</legend><div class="toolbar"><select id="tactics-target-add" aria-label="追加するTarget">${(schema.choices.Target||[]).map(x=>`<option value="${esc(x)}">${esc(x)}</option>`).join('')}</select><select id="tactics-effect-add" aria-label="追加するEffect">${(schema.choices.Effect||[]).map(x=>`<option value="${esc(x)}">${esc(x)}</option>`).join('')}</select><select id="tactics-level-add" aria-label="追加するEffectLevel">${(schema.choices.EffectLevel||[]).map(x=>`<option value="${esc(x)}">${esc(x==='0'?'0（未検出）':x)}</option>`).join('')}</select><button type="button" class="btn secondary mini" id="tactics-effect-append">1組追加</button></div><small>3列は同じ位置で対応します。SELFは対象を要確認です。編集コードの検証と戦闘用変換は別です。</small></fieldset>`:'';
  target.innerHTML=`<div class="panel-heading"><h2>ID: ${esc(row[0])}</h2>${['skill','ability','tactics'].includes(kind)?button('説明文から解析','master-desc-selected','secondary mini'):''}${button('行を削除','master-csv-delete','ghost mini')}</div><div class="master-csv-fields${isOfflineItem()?' offline-item-fields':''}">${fieldKeys().map((key,i)=>`<label>${esc(key)}${inputFor(key,row[i],i)}</label>`).join('')}</div>${extras}`;
  target.querySelectorAll('[data-master-col]').forEach(control=>{
   control.oninput=()=>{
    if(index!==selected)return;
    const column=Number(control.dataset.masterCol);
    row[column]=control.value;
    markDirty();if(column===0)target.querySelector('h2').textContent=`ID: ${row[0]}`;if(column===0||column===1||column===3)renderList();
   };
  });
  const selectedParse=target.querySelector('[data-action=master-desc-selected]');
  if(selectedParse)selectedParse.onclick=()=>attempt(()=>showDescriptionPreview('selected'));
  const tacticAppend=target.querySelector('#tactics-effect-append');
  if(tacticAppend)tacticAppend.onclick=()=>{
   if(index!==selected)return;
   const triple=[target.querySelector('#tactics-target-add').value,target.querySelector('#tactics-effect-add').value,target.querySelector('#tactics-level-add').value];
   const current=[row[4],row[7],row[8]];
   if((current[0]||current[1])&&(!current[0]||!current[1])){notice('既存のTarget・Effectが不完全です。先に修正してください。',true);return;}
   for(const [j,col] of [4,7,8].entries()){row[col]=(current[0]||current[1]) ? row[col]+'|'+triple[j] : triple[j];target.querySelector(`[data-master-col="${col}"]`).value=row[col];}
   markDirty();
  };
  const add=target.querySelector('[data-add-sub]'),clear=target.querySelector('[data-clear-sub]');
  if(add){add.onclick=()=>{
   const chosen=target.querySelector('[data-sub-choice]').value;if(!chosen)return;
   row[4]=row[4]?row[4]+'+'+chosen:chosen;
   target.querySelector('[data-master-col="4"]').value=row[4];markDirty();
  };}
  if(clear){clear.onclick=()=>{row[4]='';target.querySelector('[data-master-col="4"]').value='';markDirty();};}
  target.querySelector('[data-action=master-csv-delete]').onclick=()=>{
   if(!confirm(`ID ${row[0]} の行を削除しますか？`))return;
   rows.splice(index,1);selected=Math.min(index,rows.length-1);markDirty();renderList();renderDetail();
  };
 }
 function render(){
  if(!active())return;
  const warning=isOfflineItem()?'IDは1始まりの正の整数です（0は無効）。IconFileNameには拡張子付きの元ファイル名または空欄を指定します。':kind==='tactics'?'編集用10列とコード表記は確定済みです。複合効果はTarget／Effect／EffectLevelを|で対応させます。戦闘用Proto変換・Stage値・使用条件は未確定です。':'原本CSVの編集機能です。ゲーム実行用のデータ変換・効果組合せの完全検証とは別です。';
  view.innerHTML=`<section class="editor-screen master-csv-screen">${titleBar(TITLES[kind]+'編集','')}
   <div class="panel"><div class="toolbar"><label for="master-csv-path">CSVパス</label><input id="master-csv-path" list="master-csv-paths" style="flex:1;min-width:210px" aria-label="CSVパス" ${isOfflineItem()?'readonly':''}><datalist id="master-csv-paths"></datalist>
   ${button('CSVを開く','master-csv-open','secondary')}${button('新規CSV','master-csv-new','ghost')}${!isOfflineItem()&&expectedHash!==null&&!path.startsWith(`out/data/${kind}/`)?button('旧CSVをoutへ複製','master-csv-copy-out','secondary'):''}</div>
   <div class="actions">${button('行を追加','master-csv-add','secondary')}${['skill','ability','tactics'].includes(kind)?button('全行の説明文から解析','master-desc-all','secondary'):''}${button('検証','master-csv-validate','secondary')}${button('CSVを保存','master-csv-save','primary')}${isOfflineItem()?'':button('効果辞書を編集','effect-toggle','secondary')}<span id="master-csv-status" role="status"></span></div>
   <p class="muted">${esc(warning)} ${isOfflineItem()?'読み書き先は上記の固定パスです。':'保存先はout/data/配下です。旧配置は読み込み専用です。'}既存CSVの更新時はバックアップを作成し、外部変更があれば上書きを拒否します。</p>
   <div id="master-effects-host"></div><div id="master-desc-preview" aria-live="polite"></div>
   <div class="character-layout"><div class="character-sidebar"><div class="master-list-controls"><input type="search" id="master-csv-search" placeholder="${isOfflineItem()?'ID・名称・説明文で検索':'ID・名称・コード等で検索'}" aria-label="マスター行を検索">
   <div class="toolbar master-list-pagination"><button id="master-csv-prev" type="button" class="btn ghost mini">前へ</button><span id="master-csv-page" role="status"></span><button id="master-csv-next" type="button" class="btn ghost mini">次へ</button></div></div><div id="master-csv-list" class="character-records"></div></div>
   <div id="master-csv-detail" class="character-detail"></div></div></div></section>`;
  if(['skill','ability','tactics'].includes(kind))$('[data-action=master-desc-all]').onclick=()=>attempt(()=>showDescriptionPreview('all'));
  const effectToggle=$('[data-action=effect-toggle]');
  if(effectToggle)effectToggle.onclick=()=>{dictionaryVisible=!dictionaryVisible;renderEffectDictionary();};
  renderEffectDictionary();
  $('#master-csv-path').value=path;
  $('#master-csv-paths').innerHTML=files.map(f=>`<option value="${esc(f.path)}"></option>`).join('');
  $('#master-csv-search').value=search;
  $('#master-csv-search').oninput=e=>{search=e.target.value;page=0;renderList();resetMasterListScroll($('#master-csv-list'));};
  $('#master-csv-prev').onclick=()=>{page=Math.max(0,page-1);renderList();resetMasterListScroll($('#master-csv-list'));};
  $('#master-csv-next').onclick=()=>{page++;renderList();resetMasterListScroll($('#master-csv-list'));};
  $('[data-action=master-csv-open]').onclick=()=>attempt(async()=>{
   if(loading)return;
   if(csvDirty&&!confirm('未保存のCSV変更を破棄して開きますか？'))return;
   const input=$('#master-csv-path').value.trim(), taskSession=session;loading=true;updateStatus();
   try{
    const doc=await lockScreen(()=>api('/api/master-csv/open',{kind,path:input}));
    if(taskSession!==session||!active()||!doc)return;
    path=doc.path;expectedHash=doc.sha256;rows=doc.rows;selected=rows.length?0:-1;
    search='';page=0;revision++;csvDirty=false;state.dirty=dictionaryDirty;render();
    if(doc.issues?.length)showCsvDiagnostics(doc.issues.join('\n'));
    else if(doc.warnings?.length)notice(doc.warnings.slice(0,2).join(' / '));
   }finally{if(taskSession===session&&active()){loading=false;updateStatus();}}
  });
  const copyOld=$('[data-action=master-csv-copy-out]');
  if(copyOld)copyOld.onclick=()=>{
   if(loading)return;
   path=`out/data/${kind}/`+path.split('/').pop();expectedHash=null;markDirty();render();
   notice('旧CSVの編集内容を保持しました。新しい保存先を確認してCSVを保存してください。');
  };
  $('[data-action=master-csv-new]').onclick=()=>{
   if(loading)return;
   if(csvDirty&&!confirm('未保存のCSV変更を破棄して新規作成しますか？'))return;
   path=$('#master-csv-path').value.trim();expectedHash=null;rows=[];selected=-1;search='';page=0;markDirty();render();
  };
  $('[data-action=master-csv-add]').onclick=()=>{
   const existing=new Set(rows.map(r=>isOfflineItem()?r[0].replace(/^0+/ ,''):r[0]));let id=1;while(existing.has(String(id)))id++;
   const zeroLevelColumns = kind==='skill'?[5,6,7]:kind==='ability'?[5]:kind==='tactics'?[3,6,8,9]:[];
   const record=fieldKeys().map((_,i)=>i===0?String(id):zeroLevelColumns.includes(i)?'0':'');
   if(isOfflineItem()&&schema.fixed_names?.[id])record[1]=schema.fixed_names[id];
   rows.push(record);selected=rows.length-1;search='';$('#master-csv-search').value='';page=Math.floor(selected/MASTER_LIST_PAGE_SIZE);markDirty();renderList();renderDetail();revealMasterListRow($('#master-csv-list'),$('[data-master-index="'+selected+'"]'));
  };
  $('[data-action=master-csv-validate]').onclick=()=>attempt(async()=>{
   if(loading)return;
   const before=revision,taskSession=session;const result=await api('/api/master-csv/validate',{kind,rows:clone(rows)});
   if(taskSession!==session||!active())return;if(before!==revision){notice('検証中に編集内容が変更されました。再検証してください。',true);return;}
   notice(`編集用CSV検証成功：${result.count}件。${kind==='tactics'?'戦闘用変換は未検証です。':''} ${result.warnings.slice(0,2).join(' ')}`);
  });
  $('[data-action=master-csv-save]').onclick=()=>attempt(async()=>{
   if(loading)return;
   const dest=$('#master-csv-path').value.trim();
   if(dest!==path&&expectedHash!==null)throw Error('読込済みCSVの保存先を変更する場合は、新規CSVを作成してください。');
   const snapshot=clone(rows),oldHash=expectedHash,rev=revision,taskSession=session;
   loading=true;updateStatus();
   try{
   await api('/api/master-csv/validate',{kind,rows:snapshot});
   if(taskSession!==session||!active())return;
   if(!confirm(`${dest} に${snapshot.length}件を保存しますか？`))return;
    const result=await api('/api/master-csv/save',{kind,path:dest,rows:snapshot,expected_sha256:oldHash});
    if(taskSession!==session||!active())return;
    path=dest;expectedHash=result.sha256;
    csvDirty=rev!==revision||JSON.stringify(rows)!==JSON.stringify(snapshot);state.dirty=csvDirty||dictionaryDirty;
    notice(`保存しました: ${result.path}${result.backup?' / バックアップ: '+result.backup:''}`);
   }finally{if(taskSession===session&&active()){loading=false;updateStatus();}}
  });
  updateStatus();renderList();renderDetail();
 }
 async function start(nextKind){
  const current=++session;kind=nextKind;loading=false;dictionarySaving=false;descriptionPreview=null;schema=null;csvDirty=false;dictionaryVisible=false;dictionaryEditing=[];dictionaryHash=null;dictionaryDirty=false;dictionaryPage=0;path='';expectedHash=null;rows=[];selected=-1;search='';page=0;files=[];revision++;
  view.innerHTML='<div class="panel">マスター定義を読み込んでいます。</div>';
  try{
   const meta=await api('/api/master-csv/schema',{kind:nextKind});
   if(current!==session||!active())return;
   schema=meta;path=meta.default_path;dictionaryEditing=clone(meta.dictionary_rules||[]);dictionaryHash=meta.dictionary_sha256;render();
   const listing=await api('/api/master-csv/files',{kind:nextKind});
   if(current!==session||!active())return;
   files=listing.files||[];const target=$('#master-csv-paths');if(target)target.innerHTML=files.map(f=>`<option value="${esc(f.path)}"></option>`).join('');
  }catch(error){if(current===session&&active()){notice(error.message,true);if(!schema)showInitialLoadFailure(error.message,()=>start(nextKind));}}
 }
 return {start};
})();
