'use strict';
function openQuestRandomGenerator(management=false,returnDraft=null){
 const entries=state.questEnemies?.entries||[];
 const speedEntries=state.questSpeedCodes?.entries||[];
 const defaults={hp:[100,200],attack:[10,30],defense:[5,20],speed:[12,20],gold:[0,20],skill1:[0,0],skill2:[0,0]};
 const labels={hp:'HP',attack:'攻撃',defense:'防御',speed:'速度',gold:'Gold',skill1:'スキル1 ID',skill2:'スキル2 ID'};
 const speedOptions=selected=>speedEntries.map(entry=>`<option value="${entry.value}" ${entry.value===selected?'selected':''}>${esc(entry.label)} (${entry.value})</option>`).join('');
 const ranges=Object.entries(defaults).map(([key,[lo,hi]])=>{
  const isSpeed=key==='speed';
  return `<div class="quest-generator-range"><label>${esc(labels[key])}</label>${isSpeed?`<select data-range="${key}" data-end="min" aria-label="${esc(labels[key])}最小">${speedOptions(lo)}</select><select data-range="${key}" data-end="max" aria-label="${esc(labels[key])}最大">${speedOptions(hi)}</select>`:`<input data-range="${key}" data-end="min" aria-label="${esc(labels[key])}最小" type="number" min="0" max="4294967295" step="1" value="${lo}"><input data-range="${key}" data-end="max" aria-label="${esc(labels[key])}最大" type="number" min="0" max="4294967295" step="1" value="${hi}">`}</div>`;
 }).join('');
 const seed=(Math.floor(Math.random()*4294967295));
 const presetPanel=management?`<section class="random-preset-panel" aria-labelledby="random-preset-heading">
 <h3 id="random-preset-heading">プリセット一覧・管理</h3>
 <p class="muted">新規作成、または登録済みの条件を選んで編集し、画面下の「プリセットを保存」を押してください。クエストは生成されません。</p>
 <div class="field"><label for="random-preset-select">登録済みプリセット</label><select id="random-preset-select" disabled><option value="">読み込み中…</option></select></div>
 <div class="actions">${button('新規作成','random-preset-new','secondary mini')}${button('複製','random-preset-copy','ghost mini')}${button('削除','random-preset-delete','danger mini')}${button('再読込','random-preset-reload','ghost mini')}</div>
 <div class="field"><label for="random-preset-name">プリセット名（必須）</label><input id="random-preset-name" maxlength="80" placeholder="例: 強化素材・初級" autocomplete="off"></div>
 <p class="muted" id="random-preset-status" role="status">プリセットを読み込み中…</p>
 <div class="random-preset-jumps" aria-label="設定項目への移動"><span class="muted">設定項目</span><div class="actions">${[['enemy','敵ID'],['drop','Drop'],['rewards','初回報酬'],['general','基本条件'],['placement','配置・属性'],['status','ステータス']].map(([id,label])=>`<button type="button" class="btn ghost mini" data-random-jump="${id}">${label}</button>`).join('')}</div></div></section>`:`<section class="random-preset-panel" aria-labelledby="random-preset-heading"><h3 id="random-preset-heading">生成プリセット</h3>
 <div class="field"><label for="random-preset-select">登録済みプリセット</label><select id="random-preset-select" disabled><option value="">読み込み中…</option></select></div>
 <p class="muted" id="random-preset-summary"></p>
 <div class="actions">${button('全条件を適用','random-preset-all','secondary mini')}${button('敵候補・分類のみ適用','random-preset-enemy','ghost mini')}${button('Dropのみ適用','random-preset-drop','ghost mini')}</div>
 <p class="muted">適用した範囲の条件だけを置換します。生成件数・乱数シード・出力先は変更しません。</p>
 <details id="random-preset-save-details"><summary>現在の条件を新しいプリセットとして保存</summary>
 <div class="field"><label for="random-preset-name">新規プリセット名</label><input id="random-preset-name" maxlength="80" placeholder="例: 初級・強化素材" autocomplete="off"></div>
 <div class="actions">${button('現在の条件を登録','random-preset-add','secondary mini')}</div></details>
 <div class="actions">${button('プリセット管理','random-preset-manage','secondary mini')}${button('再読込','random-preset-reload','ghost mini')}</div>
 <p class="muted" id="random-preset-status" role="status">プリセットを読み込み中…</p><p class="muted">「プリセット管理」では生成条件を保持したまま、プリセットの新規作成・編集・複製・削除ができます。</p></section>`;
 const content=`${presetPanel}<div id="random-condition-form">
 <p class="muted">敵素材: ${entries.length}件。IDを空欄にすると全素材から抽選します。Drop候補と枠数は任意で設定できます。</p>
 <section class="random-condition-section" id="random-general-section"><h3>基本条件</h3><div class="field-row"><div class="field"><label>ウェーブ数（1～10）</label><input id="random-waves" type="number" min="1" max="10" step="1" value="3"></div><div class="field random-run-only" ${management?'hidden':''}><label>クエスト作成数（1～100）</label><input id="random-quests" type="number" min="1" max="100" step="1" value="1"></div><div class="field"><label>配置方式</label><select id="random-mode"><option value="fixed">固定配置（ランダムなマス）</option><option value="auto">自動配置（候補をランダム生成）</option></select></div></div>
 <div class="field-row"><div class="field"><label>敵数・最小（1～9）</label><input id="random-min-count" type="number" min="1" max="9" step="1" value="1"></div><div class="field"><label>敵数・最大（1～9）</label><input id="random-max-count" type="number" min="1" max="9" step="1" value="3"></div><div class="field random-run-only" ${management?'hidden':''}><label>乱数シード（0～4294967295）</label><input id="random-seed" type="number" min="0" max="4294967295" step="1" value="${seed}"></div></div>
 </section><section class="random-condition-section" id="random-enemy-section"><h3>敵ID候補</h3><div class="field-row"><div class="field"><label for="random-objecttype">全候補の敵分類（必須）</label><select id="random-objecttype"><option value="">選択してください</option><option value="0">通常敵 (0)</option><option value="1">richbox (1)</option><option value="2">poorbox (2)</option></select></div><div class="field"><label for="random-animationeffect">animationeffect（全候補）</label><input id="random-animationeffect" type="text" inputmode="numeric" value="0" placeholder="未解決は0"></div><div class="field"><label for="random-bosstype">bosstype（全配置）</label><select id="random-bosstype"><option value="0">通常 (0)</option><option value="1">通常 (1)</option><option value="2">人型ボス (2)</option><option value="3">大型ボス (3)</option></select></div></div><p class="muted">候補全体に指定値を適用します。素材名から分類しません。宝箱の場合は敵数最大1。生成後は敵・配置単位で編集できます。</p>
 <div class="field"><label for="random-enemy-ids">対象の敵ID（任意・カンマ区切り）</label><input id="random-enemy-ids" placeholder="例: 9001,9002（空欄は全件）"><small id="random-enemy-count" class="muted" role="status"></small></div>
 <div class="field"><label for="random-enemy-search">素材IDで検索して候補を追加・解除</label><input id="random-enemy-search" placeholder="例: 9001" autocomplete="off"><div id="random-enemy-results" class="select-list random-picker-results"></div><small id="random-enemy-search-status" class="muted"></small></div>
 </section><section class="random-condition-section" id="random-placement-section"><h3>配置・属性</h3>
 <div class="field" id="random-slots-field"><label>固定配置の対象マス（奥9・8・7 → 手前3・2・1）</label><div class="quest-generator-slots">${[9,8,7,6,5,4,3,2,1].map(slot=>`<label><input type="checkbox" data-random-slot="${slot}" checked> ${slot}</label>`).join('')}</div></div>
 <div class="field"><label>属性（抽選対象）</label><div class="actions">${QUEST_ATTRIBUTES.map(([name,id])=>`<label><input type="checkbox" data-random-attribute="${id}" checked> ${name}</label>`).join('')}</div></div>
 </section><section class="random-condition-section" id="random-drop-section"><h3>Drop設定（候補明細数）</h3>
 <p class="muted">登録したItem候補を配置します。重みは0.01%刻みの比率入力です。ボス（bosstype≥1）には各配置に正の重みを持つ候補が必要です。候補明細数を配置数以上に設定してください。ゲームでは1体最大1件、全体最大4件を採用します。同じItemは同一配置内で重複しません。自動配置は実際の出現数がゲーム側で決まります。</p>
 <div class="field-row"><div class="field"><label>候補明細数・最小</label><input id="random-drop-min" type="number" min="0" max="2880" step="1" value="0"></div><div class="field"><label>候補明細数・最大</label><input id="random-drop-max" type="number" min="0" max="2880" step="1" value="0"></div></div>
 <div class="field"><label>Offline ItemマスターCSV（DropのID照合）</label><select id="random-master-path"><option value="">既定のOffline Item CSVを使用</option>${state.questItemMaster?.found?`<option value="${esc(state.questItemMaster.path)}" selected>${esc(state.questItemMaster.path)}</option>`:''}</select><small id="random-master-status" class="muted">CSVの候補を確認中…</small></div>
 <div class="field"><label>マスタからItem ID・名前を検索して候補へ追加</label><input id="random-item-search" placeholder="アイテムIDまたは名前" autocomplete="off"><div id="random-item-results" class="select-list" style="max-height:140px;overflow-y:auto"></div></div>
 <div class="table-scroll"><table><thead><tr><th>Item ID</th><th>重み最小（×100）</th><th>重み最大（×100）</th><th>個数最小</th><th>個数最大</th><th>操作</th></tr></thead><tbody id="random-drop-rows"></tbody></table></div>
 <div class="toolbar">${button('Drop候補を追加','random-add-drop','secondary mini')}<span id="random-drop-status" class="muted">候補を登録すると枠数を指定できます。</span></div>
 </section><section class="random-condition-section" id="random-rewards-section"><h3>初回クリア報酬（生成する各Quest共通）</h3>${clearRewardTableHTML()}</section><section class="random-condition-section" id="random-status-section"><h3>ステータス範囲（各敵IDに対して整数で抽選）</h3><div class="quest-generator-ranges">${ranges}</div>
 <p class="muted">スキル1・2は指定したID範囲から生成します。非ゼロSkill IDはSkill Masterから選択します。同じ敵IDはクエスト内で同じステータスになります。</p>
 </section></div><div class="random-run-only" ${management?'hidden':''}><div class="field"><label>出力先</label><select id="random-output"><option value="files">新規JSONファイルとして一括保存</option><option value="editor">編集中のクエストへ反映（1件限定・未保存）</option></select></div>
 <div class="toolbar">${button('生成結果を確認','random-preview','secondary mini')}<span class="muted" id="random-status" role="status">プレビュー後に生成できます。</span></div><div id="random-result"></div></div>`;
 let planned=null,planInput='',requestVersion=0;
 const inputInt=(host,id,label)=>{const text=host.querySelector('#'+id).value.trim(),value=Number(text);if(!text||!Number.isSafeInteger(value))throw Error(label+'は整数で指定してください。');return value;};
 const parseEnemyIds=value=>{
  const ids=value.trim();if(!ids)return [];
  if(!/^[0-9]+(?:\s*,\s*[0-9]+)*$/.test(ids))throw Error('敵IDはカンマ区切りの整数で指定してください。');
  const parsed=ids.split(',').map(s=>Number(s.trim()));
  if(parsed.some(id=>!Number.isSafeInteger(id)||id<0||id>4294967295))throw Error('敵IDが整数の範囲外です。');
  if(new Set(parsed).size!==parsed.length)throw Error('敵IDが重複しています。');
  return parsed;
 };
 const readConfig=(host,forPreset=false)=>{
  const ranges={};
  for(const key of Object.keys(defaults)){
   const values=[...host.querySelectorAll(`[data-range="${key}"]`)];
   ranges[key]=values.map(node=>{const raw=node.value.trim(),value=Number(raw);if(!raw||!Number.isSafeInteger(value))throw Error(labels[key]+'の範囲は整数を入力してください。');return value;});
  }
  const enemyIds=parseEnemyIds(host.querySelector('#random-enemy-ids').value);
  const percentage=(node,label)=>{
   const raw=node.value.trim();
   if(!/^(?:0|[1-9]\d*)(?:\.\d{1,2})?$/.test(raw)||Number(raw)>100)throw Error(label+'は0～100%、0.01%単位で入力してください。');
   return Number(raw);
  };
  const rules=[...host.querySelectorAll('[data-drop-rule]')].map((row,i)=>{
   const input=name=>row.querySelector(`[data-drop="${name}"]`);
   const item=Number(input('id').value.trim());
   if(!input('id').value.trim()||(!Number.isSafeInteger(item)||item<1))throw Error('Drop候補'+(i+1)+'のItem IDは整数で指定してください。');
   const rate=[percentage(input('prob-min'),'重み最小'),percentage(input('prob-max'),'重み最大')];
   const count=['count-min','count-max'].map(name=>{
    return parseQuestRewardCount(input(name).value);
   });
   return {item_id:item,probability_percent:rate,count};
  });
  const masterPath=host.querySelector('#random-master-path').value;
  return {clear_rewards:readClearRewardRows(host),objecttype:forPreset&&host.querySelector('#random-objecttype').value===''?null:parseQuestStatusValue('objecttype','objecttype',host.querySelector('#random-objecttype').value),animationeffect:parseQuestStatusValue('animationeffect','animationeffect',host.querySelector('#random-animationeffect').value),bosstype:parseQuestStatusValue('bosstype','bosstype',host.querySelector('#random-bosstype').value),drop_rules:rules,drop_count:[inputInt(host,'random-drop-min','候補明細数最小'),inputInt(host,'random-drop-max','候補明細数最大')],
   ...(masterPath?{item_master_path:masterPath}:{}),
   wave_count:inputInt(host,'random-waves','ウェーブ数'),quest_count:forPreset?1:inputInt(host,'random-quests','クエスト作成数'),mode:host.querySelector('#random-mode').value,
   min_count:inputInt(host,'random-min-count','敵数・最小'),max_count:inputInt(host,'random-max-count','敵数・最大'),
   seed:forPreset?0:inputInt(host,'random-seed','乱数シード'),enemy_ids:enemyIds,ranges,
   slots:[...host.querySelectorAll('[data-random-slot]:checked')].map(node=>Number(node.dataset.randomSlot)),
   attributes:[...host.querySelectorAll('[data-random-attribute]:checked')].map(node=>Number(node.dataset.randomAttribute))};
 };
 modal(management?'生成プリセット管理':'クエストをランダム生成',content,async host=>{
  if(management)return false;
  const config=readConfig(host),signature=JSON.stringify(config);
  if(!planned||planInput!==signature)throw Error('現在の条件で「生成結果を確認」を実行してください。');
  const output=host.querySelector('#random-output').value;
  if(output==='editor'){
   if(config.quest_count!==1)throw Error('編集画面への反映は1件のみです。');
   if(state.dirty&&!confirm('現在の未保存の編集内容を破棄して生成結果を開きますか？'))return false;
   setDocument('quest',{path:planned.paths[0],data:planned.document,sha256:null,findings:[]});
   state.dirty=true;state.questEnemyKey=null;renderQuest();notice('生成結果を編集中に反映しました。確認してから保存してください。');return true;
  }
  if(state.dirty&&planned.paths.includes(state.doc?.path))throw Error('編集中の未保存クエストと保存先IDが重複します。先に保存するか編集を破棄してください。');
  const result=await api('/api/quest/random/create',{config,revision:planned.revision,pool_revision:planned.pool_revision});
  state.questIndex=result.index;state.files=result.index.items;drawQuestFiles();
  if(!state.dirty && result.created.length===1){
   const opened=await api('/api/document/open',{tool:'quest',path:result.created[0]});
   setDocument('quest',opened);renderQuest();drawQuestFiles();
  }
  notice(`${result.count}件のクエストを新規保存しました。`);return true;
 },management?'プリセットを保存':'生成する');
 const host=$('#modal-host'),dialog=host.querySelector('.dialog');dialog.classList.add('quest-generator-dialog');
 if(management)dialog.classList.add('quest-preset-manager');
 const currentDialog=()=>dialog.isConnected;
 let loadedMaster=state.questItemMaster?.found?state.questItemMaster:null;
 const dropRows=host.querySelector('#random-drop-rows');
 const addRule=(id='',rule=null)=>{
  if(dropRows.children.length>=32){notice('Drop候補は最大32種類です。',true);return;}
  const row=document.createElement('tr');row.dataset.dropRule='';
  row.innerHTML=`<td><input data-drop="id" type="number" min="1" max="4294967295" step="1" style="width:115px" value="${esc(id)}" aria-label="Item ID"><small class="muted random-drop-name" data-drop-name></small></td>
   <td><input data-drop="prob-min" type="number" min="0" max="100" step="0.01" value="50" style="width:85px" aria-label="重み最小%"></td>
   <td><input data-drop="prob-max" type="number" min="0" max="100" step="0.01" value="50" style="width:85px" aria-label="重み最大%"></td>
   <td><input data-drop="count-min" type="number" min="1" max="9007199254740991" step="1" value="1" style="width:80px" aria-label="個数最小"></td>
   <td><input data-drop="count-max" type="number" min="1" max="9007199254740991" step="1" value="1" style="width:80px" aria-label="個数最大"></td>
   <td><button class="btn ghost mini" type="button" data-action="random-remove-drop">削除</button></td>`;
  dropRows.appendChild(row);
  if(rule){
   for(const [key,value] of Object.entries({'prob-min':rule.probability_percent[0],'prob-max':rule.probability_percent[1],'count-min':rule.count[0],'count-max':rule.count[1]}))row.querySelector(`[data-drop="${key}"]`).value=String(value);
   renderDropInfo();return;
  }
  if(host.querySelector('#random-drop-max').value==='0'){
   host.querySelector('#random-drop-min').value='1';host.querySelector('#random-drop-max').value='1';
  }
  renderDropInfo();invalidate();row.querySelector('[data-drop=id]').focus();
 };
 host.querySelector('[data-action=random-add-drop]').onclick=()=>addRule();
 dropRows.addEventListener('click',event=>{
  const remove=event.target.closest('[data-action=random-remove-drop]');if(!remove)return;
  remove.closest('tr').remove();
  if(!dropRows.children.length){host.querySelector('#random-drop-min').value='0';host.querySelector('#random-drop-max').value='0';}
  renderDropInfo();invalidate();
 });
 const masterSelect=host.querySelector('#random-master-path');
 const masterStatus=host.querySelector('#random-master-status');
 const itemSearch=host.querySelector('#random-item-search'),itemResults=host.querySelector('#random-item-results');
 const renderDropInfo=()=>{
  for(const row of dropRows.querySelectorAll('[data-drop-rule]')){
   const value=row.querySelector('[data-drop=id]').value;
   row.querySelector('[data-drop-name]').textContent=value&&loadedMaster?.items?(loadedMaster.items[String(Number(value))]??'CSV未登録'):'';
  }
  dialog.querySelector('#random-drop-status').textContent=`Drop候補 ${dropRows.children.length}/32種類`;
 };
 dropRows.addEventListener('input',event=>{if(event.target.matches('[data-drop=id]'))renderDropInfo();});
 const renderItems=()=>{
  const q=itemSearch.value.trim().toLowerCase(),items=loadedMaster?.items||{};
  if(!q||!masterSelect.value){itemResults.innerHTML='';return;}
  const matches=Object.entries(items).filter(([id,name])=>(id+' '+name).toLowerCase().includes(q));
  const registered=new Set([...dropRows.querySelectorAll('[data-drop=id]')].filter(node=>node.value.trim()).map(node=>String(Number(node.value))));
  itemResults.innerHTML=matches.slice(0,50).map(([id,name])=>`<button type="button" class="list-item" data-random-item="${esc(id)}">${esc(id)}　${esc(name)}${registered.has(id)?'（追加済み）':''}</button>`).join('')||'<div class="muted">一致するアイテムがありません。</div>';
  if(matches.length>50)itemResults.insertAdjacentHTML('beforeend',`<div class="muted">${matches.length}件中50件を表示。IDまたは名前で絞り込んでください。</div>`);
 };
 itemSearch.addEventListener('input',renderItems);
 itemResults.addEventListener('click',event=>{
  const choice=event.target.closest('[data-random-item]');if(!choice)return;
  const existing=[...dropRows.querySelectorAll('[data-drop=id]')].find(node=>node.value.trim()!==''&&Number(node.value)===Number(choice.dataset.randomItem));
  if(existing){existing.focus();}else addRule(choice.dataset.randomItem);
  itemResults.innerHTML='';itemSearch.value='';
 });
 let masterRequestVersion=0;
 masterSelect.addEventListener('change',async()=>{
  const token=++masterRequestVersion,path=masterSelect.value;loadedMaster=null;itemResults.innerHTML='';renderDropInfo();masterStatus.textContent='CSVを読み込み中…';
  try{
   const master=await api('/api/quest/item-master'+(path?'?path='+encodeURIComponent(path):''));
   if(!masterSelect.isConnected||masterSelect.value!==path||token!==masterRequestVersion)return;
   loadedMaster=master;masterStatus.textContent=master.found?Object.keys(master.items).length+'件のItem IDを照合します。':'Offline Item CSVが未配置です。Drop生成にはCSVが必要です。';renderItems();renderDropInfo();rewardTable.refresh();
  }catch(error){if(masterSelect.isConnected&&masterSelect.value===path&&token===masterRequestVersion)masterStatus.textContent='CSVを読み込めません: '+error.message;}
 });
 (async()=>{
  try{
   const files=await api('/api/quest/item-master-files');if(!masterSelect.isConnected)return;
   const selected=masterSelect.value;
   masterSelect.innerHTML='<option value="">既定のOffline Item CSVを使用</option>'+(files.files||[]).map(file=>`<option value="${esc(file.path)}" ${selected===file.path?'selected':''}>${esc(file.path)}</option>`).join('');
   if(selected&&!masterSelect.value){const option=document.createElement('option');option.value=selected;option.textContent=selected;option.selected=true;masterSelect.appendChild(option);}
   masterSelect.dispatchEvent(new Event('change',{bubbles:true}));
  }catch(error){masterStatus.textContent='CSV一覧を取得できません: '+error.message;}
 })();
 const status=host.querySelector('#random-status'),result=host.querySelector('#random-result'),go=host.querySelector('[data-action=submit]');
 const invalidate=()=>{if(management){syncPresetControls();return;}requestVersion++;planned=null;planInput='';go.disabled=true;status.textContent='条件が変更されました。再度確認してください。';result.innerHTML='';};
 const conditionChanged=event=>{if(event.target.matches('input,select')&&!event.target.closest('.random-preset-panel')&&!['random-item-search','random-enemy-search'].includes(event.target.id))invalidate();};
 dialog.addEventListener('change',conditionChanged);
 dialog.addEventListener('input',conditionChanged);
 const updateSlots=()=>{host.querySelector('#random-slots-field').hidden=host.querySelector('#random-mode').value==='auto';};
 host.querySelector('#random-mode').addEventListener('change',updateSlots);updateSlots();
 const presetSelect=dialog.querySelector('#random-preset-select'),presetName=dialog.querySelector('#random-preset-name'),presetStatus=dialog.querySelector('#random-preset-status');
 const presetButton=action=>dialog.querySelector(`[data-action=random-preset-${action}]`);
 const conditionForm=dialog.querySelector('#random-condition-form');
 const cancel=dialog.querySelector('[data-action=cancel]');
 const footerState=document.createElement('span');footerState.className='random-footer-state muted';footerState.setAttribute('role','status');
 if(management){cancel.textContent=returnDraft?'生成画面に戻る':'閉じる';go.before(footerState);}
 else{
  const saveShortcut=document.createElement('button');saveShortcut.type='button';saveShortcut.className='btn ghost';saveShortcut.textContent='条件をプリセットに保存';saveShortcut.dataset.action='random-preset-save-shortcut';
  cancel.before(saveShortcut);saveShortcut.onclick=()=>{dialog.querySelector('#random-preset-save-details').open=true;presetName.focus();};
 }
 let library=null,presetBusy=false,presetWriteBusy=false,editingName='',baseline='';
 const selectedPreset=()=>library?.presets.find(row=>row.name===presetSelect.value);
 const formSnapshot=()=>JSON.stringify([presetName.value,...[...conditionForm.querySelectorAll('input,select')].filter(node=>!['random-enemy-search','random-item-search'].includes(node.id)&&!node.hasAttribute('data-reward-search')).map(node=>node.type==='checkbox'?node.checked:node.value)]);
 const isDirty=()=>management&&baseline!==formSnapshot();
 const rewardTable=wireClearRewardTable(dialog.querySelector('#random-rewards-section'),[],()=>loadedMaster,()=>{invalidate();syncPresetControls();});
 const defaultsConfig=readConfig(dialog,true);
 const enemyInput=dialog.querySelector('#random-enemy-ids'),enemySearch=dialog.querySelector('#random-enemy-search'),enemyResults=dialog.querySelector('#random-enemy-results');
 const renderEnemyChoices=()=>{
  let ids=[];const count=dialog.querySelector('#random-enemy-count');
  try{ids=parseEnemyIds(enemyInput.value);count.textContent=ids.length?`${ids.length}種類を抽選対象に指定`:'未指定：全敵素材から抽選';}
  catch(error){count.textContent=error.message;}
  const q=enemySearch.value.trim().toLowerCase();
  const matching=q?entries.filter(e=>(String(e.id)+' '+e.name).toLowerCase().includes(q)):[];
  const unique=[...new Map(matching.map(e=>[e.id,e])).values()];
  enemyResults.innerHTML=unique.slice(0,50).map(e=>`<button type="button" class="list-item ${ids.includes(e.id)?'active':''}" data-random-enemy="${esc(e.id)}" aria-pressed="${ids.includes(e.id)}">${ids.includes(e.id)?'解除':'追加'}　${esc(e.id)}　<small>${esc(e.name)}</small></button>`).join('');
  dialog.querySelector('#random-enemy-search-status').textContent=q?`${unique.length}件一致${unique.length>50?'（先頭50件。IDで絞り込んでください）':''}`:(entries.length?'IDを入力すると素材候補を表示します。':'素材未配置でもIDの直接入力・保存が可能です。');
 };
 enemySearch.addEventListener('input',renderEnemyChoices);enemyInput.addEventListener('input',renderEnemyChoices);
 enemyResults.addEventListener('click',event=>{
  const choice=event.target.closest('[data-random-enemy]');if(!choice)return;
  try{const ids=parseEnemyIds(enemyInput.value),id=Number(choice.dataset.randomEnemy);enemyInput.value=(ids.includes(id)?ids.filter(value=>value!==id):[...ids,id]).join(',');enemyInput.dispatchEvent(new Event('input',{bubbles:true}));enemyResults.querySelector(`[data-random-enemy="${id}"]`)?.focus({preventScroll:true});}
  catch(error){notice(error.message,true);enemyInput.focus();}
 });
 const syncPresetControls=()=>{
  const hasLibrary=!!library,selected=selectedPreset();
  presetSelect.disabled=presetBusy||!hasLibrary||!library.presets.length;
  presetName.disabled=presetBusy||!hasLibrary;
  presetButton('reload').disabled=presetBusy;
  if(management){
   conditionForm.inert=presetBusy||!hasLibrary;
   cancel.disabled=presetBusy;
   presetButton('new').disabled=presetBusy||!hasLibrary||library.presets.length>=100;
   presetButton('copy').disabled=presetBusy||!selected||library.presets.length>=100;
   presetButton('delete').disabled=presetBusy||!selected;
   go.disabled=presetBusy||!hasLibrary||!presetName.value.trim()||!isDirty()||(!editingName&&library.presets.length>=100);
   footerState.textContent=presetBusy?'処理中…':!hasLibrary?'一覧の読み込みが必要です':!editingName&&library.presets.length>=100?'登録上限に達しています':isDirty()?(presetName.value.trim()?'未保存の変更あり':'名前を入力してください（未保存）'):editingName?'保存済み':'新規作成';
  }else{
   presetButton('add').disabled=presetBusy||!hasLibrary||!presetName.value.trim()||library.presets.length>=100;
   presetButton('manage').disabled=presetBusy;
   conditionForm.inert=presetWriteBusy;dialog.querySelector('[data-action=random-preset-save-shortcut]').disabled=presetBusy;
   if(presetWriteBusy){cancel.disabled=true;go.disabled=true;}
   else if(!dialog.hasAttribute('aria-busy')){cancel.disabled=false;go.disabled=!planned;}
   for(const action of ['all','enemy','drop'])presetButton(action).disabled=presetBusy||!selected;
   dialog.querySelector('#random-preset-summary').textContent=selected?`${selected.conditions.wave_count} Wave・敵ID ${selected.conditions.enemy_ids.length||'全素材'}・Drop候補 ${selected.conditions.drop_rules.length}種類`:'';
  }
 };
 const showLibrary=(data,preferred='')=>{
  library=data;
  presetSelect.replaceChildren(new Option(management?'新規作成':data.presets.length?'選択してください':'登録済みプリセットなし',''));
  for(const row of data.presets)presetSelect.add(new Option(row.name+((row.conditions.item_master_path&&row.conditions.item_master_path!=='out/data/item/offline_item_master.csv')||row.conditions.drop_rules.some(rule=>rule.item_id===0)?'（旧Item参照・要確認）':''),row.name));
  presetSelect.value=data.presets.some(row=>row.name===preferred)?preferred:'';
  syncPresetControls();
 };
 const setField=(id,value)=>{dialog.querySelector('#'+id).value=String(value);};
 const writeConditions=(config,scope='all')=>{
  if(scope==='all'||scope==='enemy'){setField('random-enemy-ids',config.enemy_ids.join(','));for(const key of ['objecttype','animationeffect'])setField('random-'+key,config[key]??(key==='objecttype'?'':0));renderEnemyChoices();}
  if(scope==='all'){
   rewardTable.replace(config.clear_rewards||[]);
   for(const key of ['objecttype','animationeffect','bosstype'])setField('random-'+key,config[key]??(key==='objecttype'?'':0));
   for(const [id,key] of Object.entries({'random-waves':'wave_count','random-mode':'mode','random-min-count':'min_count','random-max-count':'max_count'}))setField(id,config[key]);
   for(const node of dialog.querySelectorAll('[data-random-slot]'))node.checked=config.slots.includes(Number(node.dataset.randomSlot));
   for(const node of dialog.querySelectorAll('[data-random-attribute]'))node.checked=config.attributes.includes(Number(node.dataset.randomAttribute));
   for(const node of dialog.querySelectorAll('[data-range]'))node.value=String(config.ranges[node.dataset.range][node.dataset.end==='min'?0:1]);
   updateSlots();
  }
  if(scope==='all'||scope==='drop'){
   dropRows.replaceChildren();for(const rule of config.drop_rules)addRule(rule.item_id,rule);
   setField('random-drop-min',config.drop_count[0]);setField('random-drop-max',config.drop_count[1]);
   const path=config.item_master_path||'';
   if(path&&![...masterSelect.options].some(option=>option.value===path))masterSelect.add(new Option(path,path));
   masterSelect.value=path;itemSearch.value='';masterSelect.dispatchEvent(new Event('change',{bubbles:true}));
  }
  invalidate();
 };
 const resetDraft=(row=null,copyName='')=>{
  editingName=copyName?'':row?.name||'';presetSelect.value=editingName;
  presetName.value=copyName||editingName;enemySearch.value='';
  writeConditions(row?.conditions||defaultsConfig);
  baseline=formSnapshot();conditionForm.scrollTop=0;
  if(copyName)baseline=''; // A copy is an unsaved new record until explicitly saved.
  dialog.querySelector('.dialog-error').hidden=true;dismissNotice();
  syncPresetControls();
 };
 const discardDraft=()=>!isDirty()||confirm('未保存のプリセット編集を破棄しますか？');
 const refreshPresets=async(initial=false)=>{
  if(presetBusy||(management&&!initial&&!discardDraft()))return;
  presetBusy=true;syncPresetControls();presetStatus.textContent='プリセットを読み込み中…';
  try{
   const data=await api('/api/quest/random/presets');if(!currentDialog())return;
   const preferred=presetSelect.value||(initial?(management?data.presets[0]?.name:returnDraft?.preferred):'');
   showLibrary(data,preferred);if(management)resetDraft(selectedPreset());
   presetStatus.textContent=data.presets.length?`${data.presets.length}件のプリセットを登録済みです。`:'登録済みプリセットはありません。名前と条件を入力して保存してください。';
   if(!management&&!data.presets.length&&!returnDraft)dialog.querySelector('#random-preset-save-details').open=true;
  }catch(error){if(currentDialog()){presetStatus.textContent='読み込みに失敗しました: '+error.message;notice(error.message,true);}}
  finally{presetBusy=false;syncPresetControls();if(management&&initial&&library&&!library.presets.length&&currentDialog())presetName.focus({preventScroll:true});}
 };
 const applyPreset=scope=>{
  const row=selectedPreset();if(presetBusy||!row||dialog.hasAttribute('aria-busy'))return;
  writeConditions(row.conditions,scope);if(scope!=='enemy'&&(row.conditions.drop_rules.some(rule=>rule.item_id===0)||(row.conditions.item_master_path&&row.conditions.item_master_path!=='out/data/item/offline_item_master.csv'))){presetStatus.textContent='旧Item参照のプリセットです。Offline Item CSVを選択し、Drop IDを確認してください。';return;}presetStatus.textContent=`「${row.name}」の${{all:'全条件',enemy:'敵ID',drop:'Drop設定'}[scope]}を適用しました。`;
 };
 const changePreset=async action=>{
  if(presetBusy||!library)return;
  const name=action==='delete'?editingName:presetName.value.trim();
  if(!name)return;
  let conditions;
  try{if(action!=='delete'){const {quest_count,seed,...reusable}=readConfig(dialog,true);conditions=reusable;}}
  catch(error){presetStatus.textContent=error.message;notice(error.message,true);return;}
  if(action==='delete'&&!confirm(`「${name}」を削除しますか？${isDirty()?' 未保存の変更も破棄されます。':''}`))return;
  const originalName=action==='update'?editingName:name;
  presetBusy=true;presetWriteBusy=true;syncPresetControls();
  dialog.setAttribute('aria-busy','true');
  dialog.querySelector('.dialog-error').hidden=true;
  try{
   const data=await api('/api/quest/random/presets/change',{action,name:originalName,expected_sha256:library.sha256,...(action==='update'&&name!==originalName?{new_name:name}:{}),...(conditions?{conditions}:{})});
   if(!currentDialog())return;
   showLibrary(data,action==='delete'?'':name);
   if(management){if(action==='delete')resetDraft(null);else{editingName=name;presetName.value=name;baseline=formSnapshot();if(returnDraft)returnDraft.preferred=name;}}
   else if(action==='add')presetName.value='';
   presetStatus.textContent=`「${name}」を${{add:'登録',update:'更新',delete:'削除'}[action]}しました。`;
   if(management)notice(presetStatus.textContent);
  }catch(error){if(currentDialog()){presetStatus.textContent=error.message;notice(error.message,true);}}
  finally{presetBusy=false;presetWriteBusy=false;dialog.removeAttribute('aria-busy');syncPresetControls();}
 };
 presetName.addEventListener('input',syncPresetControls);
 presetButton('reload').onclick=()=>refreshPresets();
 if(management){
  // Show the principal reusable fields first, without the per-run controls.
  conditionForm.prepend(dialog.querySelector('#random-enemy-section'),dialog.querySelector('#random-drop-section'));
  presetSelect.addEventListener('change',()=>{if(!discardDraft()){presetSelect.value=editingName;return;}resetDraft(selectedPreset());presetStatus.textContent=editingName?`「${editingName}」を編集中です。`:'新規プリセットを作成します。';});
  presetButton('new').onclick=()=>{if(!discardDraft())return;resetDraft(null);presetStatus.textContent='新規プリセットを作成します。';presetName.focus();};
  presetButton('copy').onclick=()=>{const row=selectedPreset();if(!row||!discardDraft())return;let n=1;const used=new Set(library.presets.map(p=>p.name));let name;do{const suffix=`（複製${n===1?'':n}）`;name=Array.from(row.name).slice(0,80-suffix.length).join('')+suffix;n++;}while(used.has(name));resetDraft(row,name);presetStatus.textContent='複製した条件を編集できます。保存すると新規登録します。';presetName.focus();presetName.select();};
  presetButton('delete').onclick=()=>changePreset('delete');
  for(const jump of dialog.querySelectorAll('[data-random-jump]'))jump.onclick=()=>dialog.querySelector('#random-'+jump.dataset.randomJump+'-section').scrollIntoView({block:'start',behavior:'auto'});
  cancel.onclick=()=>{if(!presetBusy&&discardDraft()){if(returnDraft){dismissNotice();openQuestRandomGenerator(false,returnDraft);}else closeDialog();}};
  go.onclick=()=>changePreset(editingName?'update':'add');
  dialog.addEventListener('keydown',event=>{if(!event.isComposing&&(event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='s'){event.preventDefault();if(!go.disabled)go.click();}});
  baseline=formSnapshot();
 }else{
  presetSelect.addEventListener('change',syncPresetControls);
  for(const action of ['all','enemy','drop'])presetButton(action).onclick=()=>applyPreset(action);
  presetButton('add').onclick=()=>{if(!dialog.hasAttribute('aria-busy'))changePreset('add');};
  // Retain raw input (including incomplete values) rather than parsing/validating it when opening management.
  const draftFields=()=>[...dialog.querySelectorAll('#random-condition-form input,#random-condition-form select,#random-output')].filter(node=>!node.closest('[data-drop-rule]')&&!node.closest('[data-clear-reward]')&&!node.hasAttribute('data-reward-search'));
  presetButton('manage').onclick=()=>{
   if(presetBusy||dialog.hasAttribute('aria-busy'))return;
   const draft={preferred:presetSelect.value,name:presetName.value,saveOpen:dialog.querySelector('#random-preset-save-details').open,
    values:draftFields().map(node=>node.type==='checkbox'?node.checked:node.value),
    rewards:[...dialog.querySelectorAll('[data-clear-reward]')].map(row=>({item_id:row.querySelector('[data-reward-id]').value,count:row.querySelector('[data-reward-count]').value})),
    rules:[...dropRows.querySelectorAll('[data-drop-rule]')].map(row=>[...row.querySelectorAll('[data-drop]')].map(node=>node.value)),
    scrollTop:dialog.querySelector('.modal-content').scrollTop};
   openQuestRandomGenerator(true,draft);
  };
  if(returnDraft){
   rewardTable.replace(returnDraft.rewards||[]);
   const fields=draftFields();
   fields.forEach((node,i)=>{const value=returnDraft.values[i];if(node.type==='checkbox')node.checked=value;else{if(node===masterSelect&&value&&![...node.options].some(o=>o.value===value))node.add(new Option(value,value));node.value=value;}});
   dropRows.replaceChildren();
   for(const values of returnDraft.rules){addRule(values[0],{probability_percent:[50,50],count:[1,1]});[...dropRows.lastElementChild.querySelectorAll('[data-drop]')].forEach((node,i)=>node.value=values[i]);}
   presetName.value=returnDraft.name;dialog.querySelector('#random-preset-save-details').open=returnDraft.saveOpen;
   masterSelect.dispatchEvent(new Event('change',{bubbles:true}));updateSlots();invalidate();
   status.textContent='管理画面から戻りました。入力条件を保持しています。生成結果を再確認してください。';
   requestAnimationFrame(()=>{if(currentDialog())dialog.querySelector('.modal-content').scrollTop=returnDraft.scrollTop;});
  }
 }
 renderEnemyChoices();renderDropInfo();syncPresetControls();refreshPresets(true);
 go.disabled=true;
 host.querySelector('[data-action=random-preview]').onclick=async()=>{
  if(management||presetWriteBusy||dialog.hasAttribute('aria-busy'))return;
  const buttonNode=host.querySelector('[data-action=random-preview]');buttonNode.disabled=true;status.textContent='生成条件を検証しています…';
  const token=++requestVersion;
  try{
   const config=readConfig(host),signature=JSON.stringify(config);
   if(host.querySelector('#random-output').value==='editor'&&config.quest_count!==1)throw Error('編集画面への反映は1件のみです。');
   const plan=await api('/api/quest/random/preview',config);
   if(!currentDialog()||token!==requestVersion)return;
   planned=plan;planInput=signature;go.disabled=presetWriteBusy;
   status.textContent=`確認済み: ${plan.paths.length}件、敵素材候補${plan.enemy_pool_count}種類、1件目のDrop候補 ${plan.drop_entry_count}件。`;
   const rows=plan.waves.slice(0,12).map(row=>`<tr><td>Wave ${row.wave}</td><td>${row.enemies.map(e=>`${e.slot!==undefined?'位置'+e.slot+': ':''}Enemy ${e.id} (bosstype ${e.bosstype??'未設定'})`).join('、')}</td></tr>`).join('');
   const drops=plan.waves.flatMap(wave=>wave.enemies.flatMap(enemy=>Object.entries(enemy.drop||{}).map(([id,item])=>
    `<tr><td>${wave.wave}</td><td>${enemy.slot!==undefined?'位置'+enemy.slot:'候補'} Enemy ${enemy.id}</td><td>${esc(id)}${loadedMaster?.items?.[id]?' '+esc(loadedMaster.items[id]):''}</td><td>${Number((item.probability*100).toFixed(2))}</td><td>${item.count}</td></tr>`))).join('');
   const statuses=Object.entries(plan.document.enemy_status).slice(0,8).map(([id,v])=>`<tr><td>${esc(id)}</td><td>${v.hp}</td><td>${v.attack}</td><td>${v.defense}</td><td>${(speedEntries.find(x=>x.value===v.speed)||{}).label||v.speed}</td><td>${QUEST_ATTRIBUTES.find(a=>a[1]===v.attribute)?.[0]||v.attribute}</td><td>${v.objecttype}</td><td>${v.animationeffect??'未設定'}</td></tr>`).join('');
   result.innerHTML=`<p>保存予定: <code>${esc(plan.paths[0])}</code>${plan.paths.length>1?` ～ <code>${esc(plan.paths.at(-1))}</code>`:''}（既存ファイルは上書きしません）</p><p>1件目の内容: ${plan.waves.length}ウェーブ・ステータス${plan.unique_enemy_count}種類</p><div class="table-scroll"><table><thead><tr><th>ウェーブ</th><th>配置・候補</th></tr></thead><tbody>${rows}</tbody></table></div>${plan.waves.length>12?`<p class="muted">ほか${plan.waves.length-12}ウェーブ</p>`:''}<h3>Dropプレビュー（1件目）</h3><div class="table-scroll"><table><thead><tr><th>Wave</th><th>配置・候補</th><th>Item ID</th><th>重み（×100）</th><th>個数</th></tr></thead><tbody>${drops||'<tr><td colspan="5">Dropなし</td></tr>'}</tbody></table></div><h3>ステータス例</h3><div class="table-scroll"><table><thead><tr><th>Enemy</th><th>HP</th><th>攻撃</th><th>防御</th><th>速度</th><th>属性</th><th>objecttype</th><th>animationeffect</th></tr></thead><tbody>${statuses}</tbody></table></div><p class="muted">初回クリア報酬：${plan.document.clear_rewards.map(row=>`${row.item_id} × ${row.count}`).join("、")||"なし"}。表示は1件目の一部です。乱数シードと設定が同じなら保存内容を再現できます。</p>`;
  }catch(error){if(currentDialog()&&token===requestVersion){invalidate();notice(error.message,true)}}finally{buttonNode.disabled=false;}
 };
}
