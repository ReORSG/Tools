'use strict';
const MASTER_LIST_PAGE_SIZE = 50;
const MOTION_STAGE_LIMIT=64, MOTION_TARGET_LIMIT=100000, MOTION_SPEED_LIMIT=10000;
const FORMATION_CSV_PATH = 'out/data/formation/formation.csv';
const PREVIOUS_FORMATION_CSV_PATH = 'out/assets/data/formation/formation.csv';
const LEGACY_FORMATION_CSV_PATH = 'out/assets/formation/formation.csv';
const MOTIONS = ['attack','attack2','attack_in','attack_out','damage','dead','def_damage','def_wait','entry','escape','flatline','landing','run','skill_all','skill_in','skill_out','wait','win'];
const EVENTS = ['hit_visual','damage_number','reaction_motion','movement_start','movement_end','cutin_show','cutin_hide','particle_show','particle_hide','voice_request','se_request','camera_shake','annotation'];
const TITLES = {home:'ツール一覧',motion:'モーション調整',formation:'編成編集',atlas:'素材ビューアー',quest:'クエスト編集',quest_routes:'ストーリー・Quest遷移辞書',scene:'シーン編集',dictionary:'アセット辞書',gacha:'ガチャ排出編集',character:'キャラクターマスター編集',skillmaster:'スキルマスター編集',abilitymaster:'Abilityマスター編集',tacticsmaster:'タクティクスマスター編集',offline_itemmaster:'オフラインアイテムマスター編集'};
const TOOL_GROUPS = [
 {title:'素材・演出', tools:[['motion','モーションの時間・イベント・移動を調整','motion timing'],['atlas','アトラスとスプライトを確認','atlas plist ExportJson sprite'],['scene','UI配置・アニメーション・音声を編集','scene UI'],['dictionary','素材を走査しアセット辞書を生成','asset dictionary']]},
 {title:'ゲーム設計', tools:[['formation','配置マスと編成効果を編集','formation CSV'],['quest','Wave・敵・報酬・Dropを編集','quest wave drop'],['quest_routes','実SceneボタンとQuestID・sidの対応を登録','story quest route dictionary CSV JSON'],['gacha','レアリティ別の排出候補を編集','gacha JSON']]},
 {title:'マスターデータ', tools:[['character','キャラクターの基本情報と能力値を編集','character CSV'],['skillmaster','スキルの説明・効果を編集','skill CSV'],['abilitymaster','Abilityの説明・効果を編集','ability passive CSV'],['tacticsmaster','タクティクスの説明・効果を編集','tactics CSV'],['offline_itemmaster','アイテムのID・名前・説明を編集','offline item CSV']]}
];
const TOOL_ENTRIES=TOOL_GROUPS.flatMap(group=>group.tools);
const NOTIFICATION_HISTORY_LIMIT=50;
const notificationHistory=[];
function matchesSearch(text,query){return query.trim().toLowerCase().split(/\s+/).every(word=>text.toLowerCase().includes(word));}
const EVENT_LABELS={hit_visual:'命中',damage_number:'ダメージ表示',reaction_motion:'被弾モーション',movement_start:'移動開始',movement_end:'移動終了',cutin_show:'カットイン表示',cutin_hide:'カットイン終了',particle_show:'エフェクト表示',particle_hide:'エフェクト終了',voice_request:'ボイス',se_request:'効果音',camera_shake:'画面揺れ',annotation:'メモ'};
const ROLE_LABELS={attacker:'攻撃側',defender:'被弾側'};
const ANCHOR_LABELS={stage_start:'開始',stage_end:'終了'};
const labeledOpt = (values, selected, labels)=>values.map(v=>`<option value="${esc(v)}" ${v===selected?'selected':''}>${esc(labels[v]||v)}</option>`).join('');
const $ = (s,parent=document)=>parent.querySelector(s);
const esc = value=>String(value??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const clone = obj=>JSON.parse(JSON.stringify(obj));
const uuid = ()=>Math.random().toString(36).slice(2,12)+Date.now().toString(36);
const opt = (values,selected)=>values.map(v=>`<option value="${esc(v)}" ${v===selected?'selected':''}>${esc(v)}</option>`).join('');
const num = (n,fallback=0)=>Number.isFinite(Number(n))?Number(n):fallback;
const int = (v,d=0)=>Number.isSafeInteger(Number(v))?Number(v):d;
const field = (id,label,value,type='text',extra='')=>`<div class="field"><label for="${esc(id)}">${esc(label)}</label><input id="${esc(id)}" type="${type}" value="${esc(value)}" ${extra}></div>`;
const button = (txt,action,klass='secondary',extra='')=>`<button type="button" class="btn ${klass}" data-action="${esc(action)}" ${extra}>${esc(txt)}</button>`;
const state={route:'motion',files:[],doc:null,docType:null,history:[],future:[],dirty:false,motion:null,motionAsset:null,motionArmature:'',motionTick:0,motionPlaying:false,motionTimer:null,dictionaryScan:null,dictionaryResult:null,atlas:null,atlasName:'',sceneSelected:'',questWave:'wave1',questEnemies:{found:false,entries:[]},questSpeedCodes:{found:false,entries:[]},questIndex:null,questItemMaster:{found:false,items:{}},viewerDirectory:'assets',viewerFolder:null,sceneAssetDirectory:'assets',pendingSceneDraft:null};
const view=$('#view');
// Reflect the existing dirty flag, without introducing a second saved-state model.
let dirtyFlag=state.dirty;
Object.defineProperty(state,'dirty',{enumerable:true,get:()=>dirtyFlag,set:value=>{dirtyFlag=Boolean(value);updateWorkspaceState();}});
function updateWorkspaceState(){
 const indicator=$('#workspace-state');if(!indicator)return;
 const text=state.dirty?(state.route==='motion'?'未反映の変更あり':'未保存の変更あり'):'';
 if(indicator.textContent!==text)indicator.textContent=text;
 indicator.hidden=!state.dirty;
}
function openNotificationHistory(){
 const entries=notificationHistory.slice().reverse();
 modal('通知履歴',entries.length?`<div class="ux-notification-list">${entries.map(entry=>`<article><div class="ux-notification-meta"><strong>${entry.bad?'要確認':'通知'}</strong><time>${esc(entry.time)}</time></div><p>${esc(entry.message)}</p></article>`).join('')}</div>`:'<p class="muted">この起動中の通知はありません。</p>',null,'閉じる');
}
function openShortcutHelp(){
 modal('キーボード操作',`<dl class="ux-shortcuts"><dt>Ctrl / Cmd + K</dt><dd>ツールを検索して移動</dd><dt>F1</dt><dd>キーボード操作を表示</dd><dt>Ctrl / Cmd + S</dt><dd>Scene・Quest・Quest遷移辞書・ガチャ・各マスターの保存、編成CSV出力、モーションプロジェクト保存</dd><dt>Ctrl / Cmd + Z / Y</dt><dd>Scene・Quest・編成の元に戻す / やり直す（入力欄を除く）</dd><dt>Ctrl / Cmd + Shift + Z</dt><dd>Scene・Quest・編成のやり直し</dd><dt>Ctrl / Cmd + D</dt><dd>Sceneの選択要素を複製</dd><dt>Space / ← / →</dt><dd>モーション再生・停止 / フレーム移動（入力欄を除く）</dd><dt>↑ / ↓ / Home / End</dt><dd>ファイル一覧・マスター一覧内の移動</dd><dt>Escape</dt><dd>ダイアログを閉じる（処理中を除く）</dd></dl><p class="muted">編成内のダイアログを開いている場合は、そのダイアログの操作が優先されます。ツール検索・ヘルプは左メニューからも開けます。</p>`,null,'閉じる');
}
function openToolFinder(){
 modal('ツールを検索',`<div class="field"><label for="tool-finder-query">名前・機能・英語名で検索</label><input id="tool-finder-query" autofocus autocomplete="off" placeholder="例: scene、報酬、CSV"></div><div id="tool-finder-count" role="status" class="muted"></div><div id="tool-finder-results" class="ux-finder-results"></div>`,null,'閉じる');
 const input=$('#tool-finder-query'),results=$('#tool-finder-results');
 const choose=id=>{closeDialog();if(id==='public-export'){route('home');if(state.route==='home')openPublicExport();}else route(id);};
 function draw(){
  const label=id=>id==='public-export'?'公開データ出力':TITLES[id];
  const entries=[['home','全ツールを一覧表示','home'],...TOOL_ENTRIES,['public-export','マスターを検証し公開用ZIPを生成','export ZIP']].filter(([id,description,keywords])=>matchesSearch(`${label(id)} ${description} ${keywords}`,input.value));
  $('#tool-finder-count').textContent=`${entries.length}件`;
  results.innerHTML=entries.map(([id,description])=>`<button type="button" class="list-item ux-finder-item" data-find-tool="${esc(id)}"><strong>${esc(label(id))}</strong><small>${esc(description)}</small></button>`).join('')||'<div class="blank">一致するツールがありません。</div>';
  results.querySelectorAll('[data-find-tool]').forEach(b=>b.onclick=()=>choose(b.dataset.findTool));
 }
 input.oninput=draw;
 input.onkeydown=e=>{if(e.isComposing)return;const first=results.querySelector('button');if(!first)return;if(e.key==='ArrowDown'){e.preventDefault();first.focus();}else if(e.key==='Enter'&&!e.repeat){e.preventDefault();first.click();}};
 results.onkeydown=e=>{if(e.isComposing)return;const rows=[...results.querySelectorAll('button')],index=rows.indexOf(e.target);if(index<0)return;if(e.key==='ArrowUp'||e.key==='ArrowDown'){e.preventDefault();(rows[index+(e.key==='ArrowUp'?-1:1)]||(e.key==='ArrowUp'?input:rows[index])).focus();}};
 draw();
}

let activeOperations=0,operationTimer=null;
let routeEpoch=0, replacementTicket=0;
const EXPLORER_BATCH_SIZE=300;let explorerLimit=EXPLORER_BATCH_SIZE;
const currentRoute=(epoch,route)=>epoch===routeEpoch&&state.route===route;
// A replacement is only committed by the newest request, in its original screen.
// Preserve edits made while the request is outstanding.
async function replaceDocument(tool,load,apply,message='未保存の編集内容があります。変更を破棄して開きますか？'){
 if(state.dirty&&!confirm(message))return;
 const epoch=routeEpoch,ticket=++replacementTicket,previous=state.doc;
 const before=previous?JSON.stringify(previous.data):null,wasDirty=state.dirty;
 const payload=await load();
 if(!currentRoute(epoch,tool)||ticket!==replacementTicket)return;
 if(state.doc!==previous||(previous&&JSON.stringify(previous.data)!==before)||state.dirty!==wasDirty){
  notice('読み込み中に編集内容が変更されたため、現在の編集を保持しました。',true);return;
 }
 return apply(payload);
}
// Keep only the screen performing a destructive read temporarily non-interactive.
async function lockScreen(task){
 const screen=view.firstElementChild;
 if(screen?.inert)return;
 if(screen){screen.inert=true;screen.setAttribute('aria-busy','true');}
 try{return await task();}finally{if(screen){screen.inert=false;screen.removeAttribute('aria-busy');}}
}
function updateOperationStatus(){
 const host=document.getElementById('operation-status');if(!host)return;
 host.hidden=activeOperations===0;
 if(!host.hidden)document.getElementById('operation-label').textContent=`読み込み・処理中（${activeOperations}件）`;
}
async function api(path,data,options={}){
 const quiet=options.quiet===true;
 if(!quiet){activeOperations++;if(operationTimer===null)operationTimer=setTimeout(()=>{operationTimer=null;updateOperationStatus()},180);}
 try{
  if(!window.pywebview?.api)throw Error('デスクトップ連携が利用できません。アプリから起動してください。');
  const response=await window.pywebview.api.request(path,data===undefined?null:data);
  if(!response || response.ok!==true){
   const detail=response?.detail??'操作を完了できません。';
   throw Error(typeof detail==='string'?detail:JSON.stringify(detail));
  }
  return response.data;
 }finally{
  if(!quiet){activeOperations=Math.max(0,activeOperations-1);if(activeOperations===0&&operationTimer!==null){clearTimeout(operationTimer);operationTimer=null;}updateOperationStatus();}
 }
}
async function bridgeImage(path){
 const uri=await api(path,undefined,{quiet:true});
 if(typeof uri!=='string'||!uri.startsWith('data:image/png;base64,'))throw Error('画像データを読み込めません。');
 return uri;
}
function showInitialLoadFailure(message,retry){
 view.innerHTML=`<section class="ux-load-failure"><h2>読み込みを完了できませんでした</h2><p>${esc(message)}</p>${button('再試行','retry-initial-load','primary')}</section>`;
 const control=$('[data-action=retry-initial-load]');control.onclick=()=>{control.disabled=true;retry();};
}
function dismissNotice(){clearTimeout(notice.timer);$('#notification').hidden=true;$('#notification-dismiss').hidden=true;}
function notice(message,bad=false){
 const element=$('#notification'),dismiss=$('#notification-dismiss');
 notificationHistory.push({message:String(message),bad:Boolean(bad),time:new Date().toLocaleTimeString('ja-JP')});
 if(notificationHistory.length>NOTIFICATION_HISTORY_LIMIT)notificationHistory.shift();
 element.textContent=message;element.hidden=false;element.classList.toggle('error',bad);
 element.setAttribute('role',bad?'alert':'status');dismiss.hidden=false;dismiss.classList.toggle('error',bad);
 const dialog=$('#modal-host .dialog'),error=dialog?.querySelector('.dialog-error');
 if(bad&&error){error.textContent=message;error.hidden=false;}
 clearTimeout(notice.timer);
 if(!bad)notice.timer=setTimeout(dismissNotice,6000);
}
function showCsvDiagnostics(message){
 const details=String(message||'CSVの形式を確認してください。');
 modal('CSVの形式・入力値の詳細',`<p>次の箇所を修正してください。元ファイルは変更されていません。</p><pre class="csv-diagnostic-text">${esc(details)}</pre>`,null,'閉じる');
}
async function attempt(fn){const epoch=routeEpoch;try{return await fn()}catch(e){
 if(epoch!==routeEpoch)return false;
 if(!$('#modal-host .dialog')&&/CSV|\.csv|[0-9]+行目/.test(String(e.message||'')))showCsvDiagnostics(e.message);
 else notice(e.message,true);
 return false;
}}
function closeDialog(){const host=$('#modal-host'),focus=host.returnFocus;if(host.querySelector('.dialog-error:not([hidden])'))dismissNotice();host.replaceChildren();$('.app-shell').inert=false;(focus?.isConnected?focus:view).focus({preventScroll:true});}
function modal(title,content,onSubmit,submitLabel='実行'){
 const host=$('#modal-host');
 const closeOnly=onSubmit==null;
 const previousFocus=host.querySelector('.dialog')?host.returnFocus:document.activeElement;
 host.returnFocus=previousFocus;
 host.innerHTML=`<div class="dialog-backdrop"><div class="dialog" role="dialog" aria-modal="true" aria-labelledby="common-dialog-title" tabindex="-1"><h2 id="common-dialog-title">${esc(title)}</h2><div class="modal-content">${content}</div><div class="dialog-error" role="alert" hidden></div><div class="actions">${closeOnly?'':button('キャンセル','cancel','ghost')}${button(submitLabel,'submit')}</div></div></div>`;
 const dialog=host.querySelector('.dialog'),cancel=dialog.querySelector('[data-action=cancel]'),submit=dialog.querySelector('[data-action=submit]');
 $('.app-shell').inert=true;
 let busy=false;
 const current=()=>host.querySelector('.dialog')===dialog;
 const close=()=>{if(current())closeDialog();};
 if(cancel)cancel.onclick=()=>{if(!busy)close();};
 submit.onclick=async()=>{
  if(busy||!current())return;
  if(closeOnly){close();return;}
  busy=true;cancel.disabled=true;submit.disabled=true;dialog.setAttribute('aria-busy','true');dialog.querySelector('.dialog-error').hidden=true;
  try{const ok=await onSubmit(host);if(ok!==false)close();}
  catch(error){notice(error.message||'操作に失敗しました。',true)}
  finally{busy=false;if(current()){cancel.disabled=false;submit.disabled=false;dialog.removeAttribute('aria-busy');}}
 };
 (dialog.querySelector('[autofocus]')||(closeOnly?submit:dialog)).focus();
}
function askText(title,label,defaultValue,submit){modal(title,field('modal-value',label,defaultValue,'text','autofocus'),async host=>{const value=$('#modal-value',host).value.trim();if(!value){notice('入力してください。',true);return false}return submit(value)},'決定');$('#modal-value').onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing&&!e.repeat){e.preventDefault();$('#modal-host [data-action=submit]')?.click();}};}
function askConfirm(title,message,submit){modal(title,`<p>${esc(message)}</p>`,submit,'確認して実行')}
function masterListPageLabel(page,total){
 const pages=Math.max(1,Math.ceil(total/MASTER_LIST_PAGE_SIZE));
 const first=total?page*MASTER_LIST_PAGE_SIZE+1:0,last=Math.min(total,(page+1)*MASTER_LIST_PAGE_SIZE);
 return `${page+1}/${pages}ページ（${first}～${last} / ${total}件）`;
}
function resetMasterListScroll(list){
 list.scrollTop=0;
}
function revealMasterListRow(list,row){
 if(!row||!list.contains(row))return;
 const bounds=list.getBoundingClientRect(),item=row.getBoundingClientRect();
 const top=bounds.top+list.clientTop,bottom=top+list.clientHeight;
 if(item.top<top)list.scrollTop+=item.top-top;
 else if(item.bottom>bottom)list.scrollTop+=item.bottom-bottom;
}
// Keyboard navigation stays inside the master list, including across page boundaries.
function wireMasterListNavigation(list,indices,indexAttribute,select){
 list.onkeydown=e=>{
  const row=e.target.closest(`[${indexAttribute}]`);if(!row||e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;
  const position=indices.indexOf(Number(row.getAttribute(indexAttribute)));if(position<0)return;
  const offsets={ArrowUp:-1,ArrowDown:1,PageUp:-MASTER_LIST_PAGE_SIZE,PageDown:MASTER_LIST_PAGE_SIZE};
  const next=e.key==='Home'?0:e.key==='End'?indices.length-1:Object.hasOwn(offsets,e.key)?Math.max(0,Math.min(indices.length-1,position+offsets[e.key])):null;
  if(next===null)return;e.preventDefault();if(next===position)return;
  select(indices[next],Math.floor(next/MASTER_LIST_PAGE_SIZE));
  const target=list.querySelector(`[${indexAttribute}="${indices[next]}"]`);if(target){revealMasterListRow(list,target);target.focus({preventScroll:true});}
 };
}
function titleBar(title,description,actions=''){return `<div class="page-heading"><h1>${esc(title)}</h1><div class="actions">${actions}</div></div>`}
function activeNav(){document.querySelectorAll('[data-route]').forEach(b=>{const active=b.dataset.route===state.route;b.classList.toggle('active',active);if(active)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current');});if($('#breadcrumb'))$('#breadcrumb').textContent=TITLES[state.route];updateWorkspaceState();}
function route(to){if(!Object.hasOwn(TITLES,to))to='home';if(to===state.route)return;if(state.dirty && ['quest','quest_routes','scene','motion','gacha','character','skillmaster','abilitymaster','tacticsmaster','offline_itemmaster'].includes(state.route) && !confirm('編集中の変更が保存されていません。移動しますか？'))return;stopMotion();if(state.route==='atlas'&&typeof AtlasStudio!=='undefined')AtlasStudio.stop();if(state.route==='scene'&&typeof SceneStudio!=='undefined')SceneStudio.reset();if(state.route==='formation')flushFormationAutosave().catch(()=>{});routeEpoch++;replacementTicket++;state.motionImageWanted=null;state.route=to;state.dirty=false;state.doc=null;state.pendingSceneDraft=null;api('/api/ui/preferences',{last_tool:to}).catch(()=>{});activeNav();render();}
function render(){switch(state.route){case 'motion':view.innerHTML='<div class="blank">モーション設定を読み込んでいます。</div>';loadMotion();break;case 'formation':renderFormation();break;case 'atlas':renderExplorer('atlas');break;case 'quest':renderExplorer('quest');break;case 'quest_routes':QuestRouteStudio.start();break;case 'scene':renderExplorer('scene');break;case 'dictionary':renderDictionary();break;case 'gacha':GachaStudio.start();break;case 'character':CharacterMasterStudio.start();break;case 'skillmaster':MasterCsvStudio.start('skill');break;case 'abilitymaster':MasterCsvStudio.start('ability');break;case 'tacticsmaster':MasterCsvStudio.start('tactics');break;case 'offline_itemmaster':MasterCsvStudio.start('offline_item');break;default:renderHome()}}
async function init(){
 document.querySelectorAll('[data-route]').forEach(b=>b.onclick=()=>route(b.dataset.route));
 $('#notification-dismiss').onclick=dismissNotice;
 $('#tool-finder-open').onclick=openToolFinder;
 $('#shortcut-help-open').onclick=openShortcutHelp;
 $('#notification-history-open').onclick=openNotificationHistory;
 const exit=$('#exit-app');
 if(exit)exit.onclick=()=>{
  const msg=state.dirty?'未保存の編集内容があります。終了しますか？':'アプリケーションを終了しますか？';
  if(!confirm(msg))return;
  attempt(async()=>{
   await flushFormationAutosave();
   await api('/api/system/stop',{});
   stopMotion();view.innerHTML='<div class="blank">終了しました。タブを閉じてください。</div>';
  });
 };
 try{const preferences=await api('/api/ui/preferences');if(TITLES[preferences.last_tool])state.route=preferences.last_tool;if(typeof preferences.scene_asset_directory==='string')state.sceneAssetDirectory=preferences.scene_asset_directory}catch{}
 activeNav();render();
}
function renderHome(){
 view.innerHTML='<section class="editor-screen home-screen">'+titleBar('ツール一覧','',button('公開データ出力','public-data-export','secondary'))+`<div class="ux-home-intro"><p>編集する対象を選択してください。素材確認からゲームデータの作成・公開まで行えます。</p><div class="field"><label for="home-tool-search">ツール検索</label><input id="home-tool-search" autocomplete="off" placeholder="名前・機能で検索（Ctrl+Kでも検索できます）"></div><div class="muted" id="home-tool-count" role="status"></div></div><div id="home-tool-groups"></div></section>`;
 const input=$('#home-tool-search'),groups=$('#home-tool-groups');
 function draw(){
  let count=0;
  groups.innerHTML=TOOL_GROUPS.map(group=>{
   const entries=group.tools.filter(([id,description,keywords])=>matchesSearch(`${TITLES[id]} ${description} ${keywords}`,input.value));count+=entries.length;
   return entries.length?`<section class="ux-tool-group"><h2>${esc(group.title)}</h2><div class="tool-grid">${entries.map(([id,description])=>`<button type="button" class="tool-card" data-open="${esc(id)}"><h2>${esc(TITLES[id])}</h2><p>${esc(description)}</p></button>`).join('')}</div></section>`:'';
  }).join('')||'<div class="blank">一致するツールがありません。</div>';
  $('#home-tool-count').textContent=`${count} / ${TOOL_ENTRIES.length}件`;
  groups.querySelectorAll('[data-open]').forEach(b=>b.onclick=()=>route(b.dataset.open));
 }
 input.oninput=draw;draw();
 $('[data-action=public-data-export]').onclick=openPublicExport;
}

function openPublicExport(){
 modal('公開データ出力',`<p>正式パスの6種マスターを検証し、Name/Descriptionを含む内容を保持して別ZIPへ保存します。説明文から効果コードを再生成しません。編集用原本を変更しません。</p>${field('public-filename','出力ZIP名（exports/ 配下）','game_data.zip')}<div class="scene-checks"><label><input id="public-quests" type="checkbox"> Quest（初回クリア報酬・分類・表示値と、保存済みQuest遷移辞書を含む）</label><label><input id="public-gacha" type="checkbox"> 常設ガチャ2種を含める</label><label><input id="public-dictionaries" type="checkbox"> 入力素材からClient用10種辞書・SHA-256一覧を生成して同梱</label></div><p class="muted">初回クリア報酬はQuest内のclear_rewardsを検証します。別の報酬JSONは使用しません。正規10進文字列の敵Skillは公開時だけ整数に変換します。</p><p class="muted">ZIPには収録データのgame_assets_manifest.jsonを含めます。完全なReleaseの目録作成、Git公開、Runtime検証は別工程です。既存ZIPは上書きしません。</p>`,async host=>{const result=await api('/api/public-data/export',{filename:$('#public-filename',host).value.trim(),include_quests:$('#public-quests',host).checked,include_gacha:$('#public-gacha',host).checked,include_dictionaries:$('#public-dictionaries',host).checked});notice(`${result.files}ファイルを出力しました: ${result.path}`);return true;},'検証してZIP出力');
}
function renderDictionary(){
 const scan=state.dictionaryScan,result=state.dictionaryResult;
 const details=scan?`<div class="dictionary-main"><div class="dictionary-results table-scroll"><table><thead><tr><th>拡張子</th><th class="count">ファイル</th><th class="count">ファイル名</th><th class="count">同名</th><th>状態</th></tr></thead><tbody>${scan.extensions.map(e=>{const changed=scan.changes.includes(e.relative_path);return `<tr><td><code>${esc(e.extension)}</code></td><td class="count">${e.files}</td><td class="count">${e.names}</td><td class="count">${e.duplicates}</td><td>${changed?(scan.expected_sha256[e.relative_path]===null?'新規':'更新あり'):'変更なし'}</td></tr>`}).join('')}</tbody></table></div><div><h3>出力先</h3><p><code>./out/dict/{拡張子}/assets_dict.json</code></p><p class="muted">対象ファイル ${scan.files.toLocaleString('ja-JP')} 件 / 更新対象 ${scan.changes.length} 件</p>${result?`<div class="notice success">${result.written.length} 件を保存、${result.unchanged.length} 件は変更なし</div>`:''}</div></div>`:'<div class="empty-info">「状態を確認」で保存せずに確認できます。「辞書を生成」は確認後に保存します。</div>';
 view.innerHTML=`<section class="editor-screen dictionary-screen">${titleBar('アセット辞書','',button('状態を確認','dictionary-preview','secondary')+button('辞書を生成','dictionary-generate'))}<div class="panel dictionary-panel"><div class="panel-heading"><h2>対象: ./assets/</h2><span class="status-inline" id="dictionary-status" role="status"></span></div>${details}</div></section>`;
 const scanDictionary=generate=>attempt(async()=>{
  const epoch=routeEpoch,controls=[...view.querySelectorAll('[data-action=dictionary-preview],[data-action=dictionary-generate]')];controls.forEach(b=>b.disabled=true);
  $('#dictionary-status').textContent='アセットを確認しています…';
  try{
   const preview=await api('/api/dictionary/preview',{});
   if(!currentRoute(epoch,'dictionary'))return;
   state.dictionaryScan=preview;state.dictionaryResult=null;renderDictionary();
   if(!generate)return;
   if(!preview.changes.length){notice('辞書は最新です。');return}
   const existing=preview.changes.filter(x=>preview.expected_sha256[x]!==null).length;
   const text=`${preview.files.toLocaleString('ja-JP')}件のアセットを確認しました。辞書${preview.changes.length}件を保存します。${existing?`既存の辞書${existing}件はバックアップを作成して更新します。`:''}`;
   modal('辞書を生成',`<p>${esc(text)}</p><p class="muted">生成時に素材を再確認します。</p><div class="validation-findings">${preview.changes.map(path=>`<p><code>${esc(path)}</code></p>`).join('')}</div>`,async()=>{
    const generated=await api('/api/dictionary/generate',{confirmation:'replace_generated_dictionaries',expected_sha256:preview.expected_sha256});
    if(!currentRoute(epoch,'dictionary'))return true;
    state.dictionaryResult=generated;state.dictionaryScan={...generated,changes:[],expected_sha256:{...preview.expected_sha256,...Object.fromEntries(generated.written.map(x=>[x.path,x.sha256]))}};renderDictionary();notice(`辞書${generated.written.length}件を保存しました。`);return true;
   },'生成する');
  }finally{if(currentRoute(epoch,'dictionary')){controls.forEach(b=>b.disabled=false);const status=$('#dictionary-status');if(status)status.textContent=''}}
 });
 $('[data-action=dictionary-preview]').onclick=()=>scanDictionary(false);
 $('[data-action=dictionary-generate]').onclick=()=>scanDictionary(true);
}

async function readFiles(kind){
 const epoch=routeEpoch;
 if(kind==='quest'){
  const index=await api('/api/quest/index');
  if(epoch===routeEpoch){state.questIndex=index;state.files=index.items;}
  return index.items;
 }
 const data=await api(`/api/files?kind=${encodeURIComponent(kind)}`);
 if(epoch===routeEpoch&&['scene','viewer'].includes(kind))state.files=data.files;
 return data.files;
}
function questId(path){const match=String(path||'').match(/\/(\d+)\.json$/);return match?Number(match[1]):null}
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

function renderExplorer(kind){explorerLimit=EXPLORER_BATCH_SIZE;state.files=[];if(kind==='atlas'){state.atlas=null;state.viewerFolder=null;}if(kind==='quest')state.questIndex=null;const description={atlas:'plist/ExportJsonを一覧から選択し、アトラスの構造とスプライトを確認します。',quest:'QuestのWave・敵・Dropを編集します。保存前に既存のQuest検証を実行します。',scene:'Scene v2のUI配置をプレビューし、位置・倍率・回転を調整します。'}[kind];view.innerHTML='<section class="editor-screen">'+titleBar(TITLES[kind],'',kind==='quest'?button('新規クエスト','new-quest')+button('ID指定で新規','new-quest-id','secondary')+button('ランダム生成','quest-random','secondary')+button('プリセット管理','quest-random-presets','ghost')+button('サンプル','demo-quest','ghost'):kind==='scene'?button('新規シーン','new-scene')+button('旧素材参照を変換','scene-source-migration','secondary'):'')+`<div class="split tool-split"><div class="panel file-panel"><div class="panel-heading"><h2>ファイル</h2>${button('更新','refresh-files','ghost mini')}</div><div class="ux-file-search"><input class="filter-input" id="file-filter" placeholder="名前・パスで絞り込む" aria-label="ファイル検索"><button type="button" id="file-filter-clear" class="btn ghost mini" aria-label="ファイル検索を解除" disabled>解除</button></div><div id="file-count" class="muted ux-file-count" role="status">読み込み中</div><div id="file-list" class="select-list" aria-label="ファイル一覧"><div class="blank">ファイル一覧を読み込み中です。</div></div></div><div id="editor" class="panel"><div class="blank">ファイルを選択してください。</div></div></div></section>`;
  $('[data-action=refresh-files]').onclick=()=>attempt(async()=>{const control=$('[data-action=refresh-files]');if(control.disabled)return;control.disabled=true;try{await reloadFileList(kind);if(control.isConnected)notice('ファイル一覧を更新しました。');}finally{if(control.isConnected)control.disabled=false;}});
 const filter=$('#file-filter'),clear=$('#file-filter-clear'),list=$('#file-list');
 filter.oninput=()=>{clear.disabled=!filter.value;explorerLimit=EXPLORER_BATCH_SIZE;drawFileList(kind);list.scrollTop=0;};
 clear.onclick=()=>{filter.value='';filter.oninput();filter.focus();};
 filter.onkeydown=e=>{if(e.isComposing)return;if(e.key==='ArrowDown'){const first=list.querySelector('[data-file],[data-folder]');if(first){e.preventDefault();first.focus();}}else if(e.key==='Escape'&&filter.value){e.preventDefault();clear.click();}};
 list.onkeydown=e=>{if(e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;const rows=[...list.querySelectorAll('[data-file],[data-folder]')],index=rows.indexOf(e.target);if(index<0)return;const next=e.key==='Home'?0:e.key==='End'?rows.length-1:e.key==='ArrowUp'?index-1:e.key==='ArrowDown'?index+1:null;if(next===null)return;e.preventDefault();const target=next<0?filter:rows[Math.min(next,rows.length-1)];target?.focus();};
 if(kind==='quest'){
  const epoch=routeEpoch;
  attempt(async()=>{
   const [items,enemies,speeds]=await Promise.all([
    api('/api/quest/item-master'),api('/api/quest/enemies'),api('/api/quest/speed-codes')]);
   if(!currentRoute(epoch,'quest'))return;
   state.questItemMaster=items;state.questEnemies=enemies;state.questSpeedCodes=speeds;
   if(state.doc){const focus=document.activeElement;if(!focus?.closest('#editor input,#editor textarea,#editor select'))renderQuest();}
  });
  const openRandom=(management,trigger)=>attempt(async()=>{
   const epoch=routeEpoch;
   // One launch at a time; do not replace an already open dialog when a request finishes.
   await lockScreen(async()=>{
    const [speeds,enemies]=await Promise.all([state.questSpeedCodes?.found?state.questSpeedCodes:api('/api/quest/speed-codes'),state.questEnemies?.found?state.questEnemies:api('/api/quest/enemies')]);
    if(!currentRoute(epoch,'quest')||$('#modal-host .dialog'))return;state.questSpeedCodes=speeds;state.questEnemies=enemies;openQuestRandomGenerator(management);$('#modal-host').returnFocus=trigger;
   });
  });
  $('[data-action=quest-random]').onclick=event=>openRandom(false,event.currentTarget);
  $('[data-action=quest-random-presets]').onclick=event=>openRandom(true,event.currentTarget);
  const createQuest=demo=>attempt(()=>replaceDocument('quest',async()=>{
   const index=await api('/api/quest/index');
   if(index.next_id===null)throw Error('クエストIDが上限に達しています。');
   const payload=demo?await api('/api/demo/quest'):{data:{clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'fixed',slots:{}}}},findings:[]};
   return {index,payload:{...payload,path:`out/quest/${index.next_id}.json`,sha256:null}};
  },({index,payload})=>{state.questIndex=index;setDocument('quest',payload);state.dirty=true;renderQuest();drawQuestFiles();},'現在の未保存の編集内容を破棄して新規作成しますか？'));
  $('[data-action=new-quest]').onclick=()=>createQuest(false);
  $('[data-action=new-quest-id]').onclick=()=>attempt(()=>replaceDocument('quest',()=>api('/api/quest/index'),index=>{
   modal('QuestIDを指定して新規作成',`<p>実データで確定したQuestID（ストーリーの場合はsid）を指定します。章番号や話数からIDを推測しません。</p>${field('new-quest-id-value','QuestID（0～4294967295）','','text','inputmode="numeric" autofocus')}`,host=>{
    const text=$('#new-quest-id-value',host).value;
    if(!/^(0|[1-9][0-9]{0,9})$/.test(text)||Number(text)>4294967295)throw Error('正規10進表記のu32整数が必要です。');
    if(index.items.some(item=>item.id===Number(text)))throw Error('同じQuestIDが存在します。既存Questを編集してください。');
    state.questIndex=index;setDocument('quest',{data:{clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'fixed',slots:{}}}},path:`out/quest/${text}.json`,sha256:null,findings:[]});state.dirty=true;renderQuest();drawQuestFiles();return true;
   },'新規作成');
  },'現在の未保存の編集内容を破棄して新規作成しますか？'));

  $('[data-action=demo-quest]').onclick=()=>createQuest(true);
 }
 if(kind==='scene')$('[data-action=scene-source-migration]').onclick=()=>attempt(openSceneSourceMigration);
 if(kind==='scene')$('[data-action=new-scene]').onclick=()=>attempt(async()=>{
  await replaceDocument('scene',async()=>(await api('/api/files?kind=scene')).files,files=>modal('新規シーン',field('new-scene-name','シーン名（同名のJSONファイルとして保存）',''),host=>{
   const name=$('#new-scene-name',host).value.trim();
   if(!validSceneFilename(name)){notice(`シーン名は${SCENE_NAME_FORMAT}で指定してください。`,true);return false;}
   const path=sceneFilePath(name);
   if(files.some(f=>f.path.toLowerCase()===path.toLowerCase())){notice('同名のシーンファイルが存在します。',true);return false;}
   setDocument('scene',{data:{version:2,scene:name,assets:{background:{},bgm:{},se:{},ui:{image:{},button:{},'toggle button':{},window:{}},animation:{}},asset_order:[],critical:[],prefetch:[]},path,sha256:null,findings:[]});
   state.dirty=true;renderScene();drawFileList('scene');return true;
  },'作成'),'現在の未保存の編集内容を破棄して新規作成しますか？');
 });
 attempt(()=>reloadFileList(kind));}
// Conversion is explicit, previewed and hash-checked. No scene draft or source file is modified.
async function openSceneSourceMigration(){
 if(state.dirty||state.pendingSceneDraft){notice('編集中のシーンを保存し、未解決の下書きを確認してから変換してください。',true);return;}
 const epoch=routeEpoch;
 const choices=Object.create(null);
 const scan=async()=>api('/api/scene/source-migration',{choices});
 const report=await lockScreen(scan);
 if(!report||!currentRoute(epoch,'scene')||state.dirty||$('#modal-host .dialog'))return;
 function display(plan){
  const rows=plan.scenes.filter(s=>s.status!=='unchanged');
  const refChoices=[];
  const details=rows.map(s=>`<details ${s.status==='blocked'?'open':''}><summary>${esc(s.path)} — ${s.status==='ready'?'変換可能':'要確認'}（${s.references.length}参照）</summary>${s.references.map(r=>{
   const ix=refChoices.length;refChoices.push(r);
   const options=r.candidates.map((c,i)=>`<option value="${i}" ${r.selected&&JSON.stringify(r.selected)===JSON.stringify(c)?'selected':''}>${esc(c.plist+' / '+c.sprite)}</option>`).join('');
   return `<div class="field"><label>${esc(r.label)}</label><div class="muted" style="overflow-wrap:anywhere">${esc(r.file)}</div>${r.match_method==='legacy_filename_sha256'?'<div class="muted">旧生成PNGなし：ファイル名のSHA-256で照合</div>':''}${r.candidates.length?`<select aria-label="元plistとキー" data-migration-choice="${ix}"><option value="">選択してください</option>${options}</select>`:''}${r.error?`<p class="muted">${esc(r.error)}</p>`:''}</div>`;
  }).join('')}${s.errors.length?`<div class="muted" style="overflow-wrap:anywhere">${s.errors.map(e=>`<div>${esc(e)}</div>`).join('')}</div>`:''}</details>`).join('');
  const warnings=plan.scan_warnings.length?`<details><summary>素材走査時の通知 ${plan.scan_warnings.length}件</summary>${plan.scan_warnings.map(w=>`<div class="muted" style="overflow-wrap:anywhere">${esc(w)}</div>`).join('')}</details>`:'';
  modal('旧Scene素材参照の変換',`<p>旧生成PNGと元plistの復元RGBAを照合します。旧PNGがない場合は旧ファイル名のSHA-256から元plistを照合します。変換可能なSceneだけをバックアップ付きで更新し、生成PNGは作成・削除しません。候補を選択した場合は再検証してください。</p><p><strong>変換可能 ${plan.ready}件 ／ 要確認 ${plan.blocked}件 ／ 変更不要 ${plan.unchanged}件</strong></p><div class="actions">${button('選択内容を再検証','migration-recheck','secondary')}</div><div class="select-list" style="max-height:45vh;overflow:auto">${details||'<p>変換対象はありません。</p>'}${warnings}</div>`,plan.ready?async()=>{
   if(state.dirty||state.pendingSceneDraft)throw Error('未保存内容を確認してください。');
   const result=await api('/api/scene/source-migration',{choices,expected_plan:plan.plan_sha256});
   if(state.docType==='scene'&&result.saved.some(s=>s.path===state.doc?.path)){
    const path=state.doc.path;const opened=await api('/api/document/open',{tool:'scene',path});
    setDocument('scene',opened);rerenderDoc();await offerDraftRecovery('scene',path);
   }
   await reloadFileList('scene');
   modal('変換結果',`<p>変換済み ${result.saved.length}件 ／ 要確認 ${result.blocked}件 ／ 保存失敗 ${result.failed.length}件</p><div class="select-list" style="max-height:45vh;overflow:auto">${result.saved.map(s=>`<div style="overflow-wrap:anywhere">${esc(s.path)}<small>バックアップ: ${esc(s.backup)}</small></div>`).join('')}${result.failed.map(s=>`<div>${esc(s.path+': '+s.error)}</div>`).join('')}</div>`,null,'閉じる');return true;
  }:null,plan.ready?'変換可能なSceneを更新':'閉じる');
  const host=$('#modal-host');
  const submit=host.querySelector('[data-action=submit]');
  host.querySelectorAll('[data-migration-choice]').forEach(select=>select.onchange=()=>{
   if(host.querySelector('.dialog')?.getAttribute('aria-busy')==='true')return;
   const r=refChoices[Number(select.dataset.migrationChoice)];
   if(select.value==='')delete choices[r.choice_key];else choices[r.choice_key]=r.candidates[Number(select.value)];
   if(plan.ready)submit.disabled=true;
  });
  const check=host.querySelector('[data-action=migration-recheck]');
  check.onclick=()=>attempt(async()=>{const dialog=host.querySelector('.dialog');if(dialog.getAttribute('aria-busy')==='true')return;check.disabled=true;submit.disabled=true;dialog.setAttribute('aria-busy','true');try{const result=await scan();if(dialog.isConnected)display(result);}finally{if(dialog.isConnected){dialog.removeAttribute('aria-busy');check.disabled=false;submit.disabled=Boolean(plan.ready);}}});
 }
 display(report);
}
async function loadViewerFolder(path){
 const epoch=routeEpoch;
 const folder=await api(`/api/viewer/folder?directory=${encodeURIComponent(path)}`);
 if(!currentRoute(epoch,'atlas')||state.viewerDirectory!==path)return; // A newer folder selection supersedes this response.
 state.viewerFolder=folder;
 if(state.route==='atlas'&&$('#file-list'))drawFileList('atlas');
}
async function reloadFileList(kind){
 const epoch=routeEpoch, list=$('#file-list'), count=$('#file-count');
 if(list)list.setAttribute('aria-busy','true');
 if(count)count.textContent='読み込み中…';
 try{
  if(kind==='atlas'){
   const path=state.viewerDirectory||'assets';
   await Promise.all([readFiles('viewer'),loadViewerFolder(path)]);
  }else await readFiles(kind);
  if(currentRoute(epoch,kind))drawFileList(kind);
 }catch(error){
  if(currentRoute(epoch,kind)&&count){count.textContent='読み込み失敗 — 更新で再試行';if(!list.querySelector('[data-file],[data-folder]'))list.innerHTML='<div class="blank">一覧を読み込めませんでした。「更新」で再試行できます。</div>';}
  throw error;
 }finally{list?.removeAttribute('aria-busy');}
}
function setExplorerCount(total,visible=total,folders=0){
 const count=$('#file-count');if(count)count.textContent=`${visible} / ${total}件${folders?`・フォルダー ${folders}件`:''}`;
}
function drawFileList(kind){
 const list=$('#file-list');if(!list)return;const top=list.scrollTop;
 const focused=document.activeElement,attribute=list.contains(focused)?['data-file','data-folder','data-quest-title','data-quest-move'].find(key=>focused.hasAttribute(key)):null;
 const value=attribute?focused.getAttribute(attribute):null,delta=focused?.getAttribute('data-delta');
 try{drawFileListContent(kind);}finally{list.scrollTop=top;}
 if(attribute){const replacement=[...list.querySelectorAll(`[${attribute}]`)].find(row=>row.getAttribute(attribute)===value&&row.getAttribute('data-delta')===delta);replacement?.focus({preventScroll:true});}
}
function explorerMore(list,kind,total){
 if(total<=explorerLimit)return;
 list.insertAdjacentHTML('beforeend',`<div class="explorer-more"><span>${explorerLimit} / ${total}件</span>${button('さらに表示','explorer-more','secondary mini')}</div>`);
 list.querySelector('[data-action=explorer-more]').onclick=()=>{explorerLimit+=EXPLORER_BATCH_SIZE;drawFileList(kind);};
}
function drawFileListContent(kind){if(kind==='quest'){drawQuestFiles();return}
 if(kind==='atlas'){
  const path=state.viewerDirectory||'assets';
  const all=state.files.filter(f=>f.path.startsWith('assets/'));
  const query=($('#file-filter')?.value||'').trim().toLowerCase();
  const folder=state.viewerFolder?.directory===path?state.viewerFolder:null;
  const matching=query?all.filter(f=>f.path.toLowerCase().includes(query)):(folder?.files||[]);
  const directories=query?[]:(folder?.directories||[]).map(d=>d.path);
  const current=path.split('/').slice(1).join('/')||'assets';
  const parent=path==='assets'?'assets':path.split('/').slice(0,-1).join('/');
  $('#file-list').innerHTML=`<div class="viewer-directory"><strong title="${esc(path)}">${esc(current)}</strong>${path!=='assets'?'<button class="btn mini ghost" data-folder="'+esc(parent)+'">上の階層へ</button>':''}</div>`+
   directories.map(d=>`<button class="list-item viewer-folder" data-folder="${esc(d)}" title="${esc(d)}">▸ ${esc(d.split('/').pop())}<small>フォルダー</small></button>`).join('')+
   matching.slice(0,explorerLimit).map(f=>`<button class="list-item ${state.atlas?.path===f.path?'active':''}" aria-pressed="${state.atlas?.path===f.path}" data-file="${esc(f.path)}" title="${esc(f.path)}">${esc(f.path.split('/').pop())}<small class="small-path">${esc(f.path)}${typeof f.size==='number'?' · '+(f.size/1024).toFixed(1)+' KB':''}</small></button>`).join('')+
   (!folder&&!query?'<div class="blank">フォルダーを読み込み中です。</div>':!directories.length&&!matching.length?'<div class="blank">このフォルダーに対象ファイルはありません。</div>':'');
  setExplorerCount(matching.length,Math.min(explorerLimit,matching.length),directories.length);
  explorerMore($('#file-list'),kind,matching.length);
  $('#file-list').querySelectorAll('[data-folder]').forEach(b=>b.onclick=()=>attempt(async()=>{
   state.viewerDirectory=b.dataset.folder;state.viewerFolder=null;explorerLimit=EXPLORER_BATCH_SIZE;drawFileList(kind);$('#file-list').scrollTop=0;
   await loadViewerFolder(state.viewerDirectory);
  }));
  $('#file-list').querySelectorAll('[data-file]').forEach(b=>b.onclick=()=>attempt(async()=>{
   await openExplorerFile('atlas',b.dataset.file);
  }));
  return;
 }
const filter=($('#file-filter')?.value||'').toLowerCase();const found=state.files.filter(f=>f.path.toLowerCase().includes(filter));$('#file-list').innerHTML=found.length?found.slice(0,explorerLimit).map(f=>`<button class="list-item ${state.docType===kind&&state.doc?.path===f.path?'active':''}" aria-pressed="${state.docType===kind&&state.doc?.path===f.path}" data-file="${esc(f.path)}" title="${esc(f.path)}">${esc(f.path.split('/').pop())}<small class="small-path">${esc(f.path)} · ${(f.size/1024).toFixed(1)} KB</small></button>`).join(''):'<div class="blank">対象ファイルがありません。</div>';
 setExplorerCount(found.length,Math.min(explorerLimit,found.length));
 explorerMore($('#file-list'),kind,found.length);
 $('#file-list').querySelectorAll('[data-file]').forEach(b=>b.onclick=()=>attempt(async()=>{
 await openExplorerFile(kind,b.dataset.file);
 }));}
async function openExplorerFile(kind,path){
 if(kind==='atlas'){
  return replaceDocument(kind,()=>api('/api/atlas/open',{path}),result=>{state.atlas=result;state.atlas.path=path;state.atlasName='';renderAtlas();drawFileList(kind);});
 }
 if(state.dirty&&state.docType===kind&&state.doc?.path===path)return;
 return replaceDocument(kind,()=>api('/api/document/open',{tool:kind,path}),async result=>{
  setDocument(kind,result);rerenderDoc();drawFileList(kind);await offerDraftRecovery(kind,path);
 });
}
const SCENE_RESERVED=/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i;
const SCENE_NAME_MAX_LENGTH=120;
const SCENE_NAME_FORMAT=`半角英小文字で始まる英小文字・数字・_（1～${SCENE_NAME_MAX_LENGTH}文字、scene_indexは予約名）`;
function validSceneFilename(name){
 return typeof name==='string'&&name.length<=SCENE_NAME_MAX_LENGTH&&
  !SCENE_RESERVED.test(name)&&SceneStudio.validSceneName(name);
}
function sceneFilePath(name){return `out/scene/${name}.json`}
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
function readClearRewardRows(host){
 return [...host.querySelectorAll('[data-clear-reward]')].map((row,index)=>{
  const id=row.querySelector('[data-reward-id]').value.trim();
  if(!/^[1-9][0-9]{0,9}$/.test(id)||Number(id)>4294967295)throw Error(`初回報酬${index+1}: Item IDは1～4294967295の整数です。`);
  return {item_id:Number(id),count:parseQuestRewardCount(row.querySelector('[data-reward-count]').value)};
 });
}
function clearRewardTableHTML(){return `<p class="muted">初回クリア時のみ付与します。空欄の一覧は報酬なし（[]）。同じItem IDの複数明細も保持します。Dropの4枠には含めません。</p><div class="table-scroll"><table><thead><tr><th>Item ID / 名称</th><th>個数</th><th>操作</th></tr></thead><tbody data-reward-rows></tbody></table></div><div class="toolbar">${button('報酬を追加','add-clear-reward','secondary mini')}<span class="muted" data-reward-summary></span></div><div class="field"><label>Item ID・名称で検索して追加</label><input data-reward-search placeholder="IDまたは名称" autocomplete="off"><div class="select-list" data-reward-results style="max-height:140px;overflow:auto"></div></div>`;}
function wireClearRewardTable(host,initial,masterProvider,onChange=()=>{}){
 const body=host.querySelector('[data-reward-rows]'),search=host.querySelector('[data-reward-search]'),results=host.querySelector('[data-reward-results]');
 const refresh=()=>{
  const items=masterProvider()?.items||{};
  for(const row of body.querySelectorAll('[data-clear-reward]')){const id=row.querySelector('[data-reward-id]').value;row.querySelector('[data-reward-name]').textContent=items[id]??(id?'マスター未確認':'');}
  host.querySelector('[data-reward-summary]').textContent=`${body.children.length}明細`;
  const q=search.value.trim().toLowerCase();results.innerHTML=q?Object.entries(items).filter(([id,name])=>(id+' '+name).toLowerCase().includes(q)).slice(0,50).map(([id,name])=>`<button type="button" class="list-item" data-reward-choice="${esc(id)}">${esc(id)} ${esc(name)}</button>`).join('')||'<div class="muted">一致するItemがありません。</div>':'';
 };
 const add=(row={item_id:'',count:1},focus=false)=>{const tr=document.createElement('tr');tr.dataset.clearReward='';tr.innerHTML=`<td><input data-reward-id inputmode="numeric" aria-label="報酬Item ID" value="${esc(row?.item_id??'')}"><small data-reward-name class="muted"></small></td><td><input data-reward-count inputmode="numeric" aria-label="報酬個数" value="${esc(row?.count??'')}"></td><td>${button('削除','remove-clear-reward','danger mini')}</td>`;body.append(tr);refresh();if(focus)tr.querySelector('[data-reward-id]').focus();};
 const replace=rows=>{body.replaceChildren();for(const row of rows||[])add(row);refresh();};
 host.querySelector('[data-action=add-clear-reward]').onclick=()=>{add(undefined,true);onChange();};
 body.addEventListener('input',()=>{refresh();onChange();});
 body.addEventListener('click',e=>{const b=e.target.closest('[data-action=remove-clear-reward]');if(b){b.closest('tr').remove();refresh();onChange();}});
 search.oninput=refresh;results.onclick=e=>{const b=e.target.closest('[data-reward-choice]');if(b){add({item_id:b.dataset.rewardChoice,count:1});search.value='';refresh();onChange();}};
 replace(initial);return {replace,refresh};
}
function openQuestClearRewards(){
 const d=state.doc;if(!d)return;
 modal('初回クリア報酬',clearRewardTableHTML(),host=>{
  const rows=readClearRewardRows(host),master=state.questItemMaster;
  if(master?.found&&rows.some(row=>!Object.hasOwn(master.items,String(row.item_id))))throw Error('Offline Item Masterに存在しないIDがあります。');
  changeDoc(doc=>doc.clear_rewards=rows);renderQuest();return true;
 },'設定を反映');
 const host=$('#modal-host');wireClearRewardTable(host,Array.isArray(d.data.clear_rewards)?d.data.clear_rewards:[],()=>state.questItemMaster);
}
function openQuestMetadata(){
 const d=state.doc;if(!d)return;
 const controls=[];
 const select=(key,kind,value,location)=>{const i=controls.push({key,kind,location})-1;return questStatusFieldHTML(key,key,kind,value).replace(/id="quest-status-[^"]+" data-status-field="[^"]+"/,`data-meta-field="${i}"`);};
 let content='<p class="muted">敵分類は敵ID単位、bosstypeはWave内の主配置・候補Index単位です。表示値が未解決の場合は0を指定します。設定はQuest本体の保存で確定します。</p><h3>敵定義</h3><div class="table-scroll"><table><thead><tr><th>EnemyID</th><th>objecttype</th><th>animationeffect</th></tr></thead><tbody>';
 for(const [id,row] of Object.entries(d.data.enemy_status||{})){if(!row||typeof row!=='object')continue;content+=`<tr><td>${esc(id)}</td><td>${select('objecttype','objecttype',row.objecttype,['enemy_status',id])}</td><td>${select('animationeffect','animationeffect',row.animationeffect,['enemy_status',id])}</td></tr>`;}
 content+='</tbody></table></div><h3>配置別bosstype</h3><div class="table-scroll"><table><thead><tr><th>Wave</th><th>主配置 / 候補Index</th><th>EnemyID</th><th>bosstype</th></tr></thead><tbody>';
 for(const [wave,w] of Object.entries(d.data)){if(!/^wave[1-9][0-9]*$/.test(wave))continue;const p=w?.placement;if(!p)continue;const key=p.mode==='fixed'?'slots':'candidates';for(const [idx,row] of Object.entries(p[key]||{})){if(!row||typeof row!=='object')continue;content+=`<tr><td>${esc(wave)}</td><td>${esc(idx)}</td><td>${esc(row.id)}</td><td>${select('bosstype','bosstype',row.bosstype,[wave,'placement',key,idx])}</td></tr>`;}}
 content+='</tbody></table></div>';
 modal('Quest分類・表示設定',content,host=>{
  if(state.doc!==d)throw Error('Questが切り替わりました。');
  const updates=[...host.querySelectorAll('[data-meta-field]')].map(node=>{const c=controls[Number(node.dataset.metaField)];try{return [c,parseQuestStatusValue(c.key,c.kind,node.value)];}catch(error){node.focus();throw error;}});
  changeDoc(doc=>{for(const [c,value] of updates){const row=c.location.reduce((obj,key)=>obj[key],doc);row[c.key]=value;}});
  renderQuest();return true;
 },'設定を反映');
}
function showJsonEditor(){const text=JSON.stringify(state.doc.data,null,2);modal('JSON（高度な編集）',`<textarea id="json-code" class="json-source" spellcheck="false">${esc(text)}</textarea>`,async host=>{let val;const raw=$('#json-code',host).value;if(state.docType==='quest')await api('/api/quest/json-check',{text:raw});try{val=JSON.parse(raw)}catch(e){notice(e.message,true);return false}if(!val||Array.isArray(val)||typeof val!=='object'){notice('最上位のJSONオブジェクトが必要です。',true);return false}changeDoc(d=>{Object.keys(d).forEach(k=>delete d[k]);Object.assign(d,val)});rerenderDoc();return true},'反映')}
function renderAtlas(){AtlasStudio.render()}
function renderFormation(){view.innerHTML='<section class="editor-screen formation-screen">'+titleBar('編成編集','',button('CSVを読み込む','formation-load','secondary')+button('旧配置から読込','formation-load-legacy','ghost'))+`<iframe id="formation-iframe" title="編成編集" class="workspace-iframe" src="about:blank"></iframe></section>`;
 const frame=$('#formation-iframe');
 const loadButtons=[...view.querySelectorAll('[data-action=formation-load],[data-action=formation-load-legacy]')];loadButtons.forEach(b=>b.disabled=true);
 frame.srcdoc=new TextDecoder('utf-8').decode(Uint8Array.from(atob(window.__FORMATION_HTML_B64__),x=>x.charCodeAt(0)));
 let importTicket=0;
 const loadCsv=async legacy=>{
  const ticket=++importTicket;const files=await readFiles('formation');if(!frame.isConnected||ticket!==importTicket)return;
  const selected=legacy?([PREVIOUS_FORMATION_CSV_PATH,LEGACY_FORMATION_CSV_PATH].find(path=>files.some(f=>f.path===path))||PREVIOUS_FORMATION_CSV_PATH):FORMATION_CSV_PATH;
  if(!files.some(file=>file.path===selected)){notice(selected+' がありません。',true);return}
  const doc=await api('/api/document/open',{tool:'formation',path:selected});if(!frame.isConnected||ticket!==importTicket)return;
  // Stage the source digest until the iframe confirms an actual import.
  formationImport={frame,ticket,path:selected,hash:doc.sha256,legacy};
  frame.contentWindow.postMessage({type:'formation_import',csv:doc.csv,importTicket:ticket},'*');
 };
 $('[data-action=formation-load]').onclick=()=>attempt(()=>loadCsv(false));
 $('[data-action=formation-load-legacy]').onclick=()=>attempt(()=>loadCsv(true));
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
 if(event.data?.type==='formation_ready'){view.querySelectorAll('[data-action=formation-load],[data-action=formation-load-legacy]').forEach(b=>b.disabled=false);return;}
 if(event.data?.type==='formation_import_accepted'){
  const pending=formationImport;if(!pending||pending.frame.contentWindow!==event.source||pending.ticket!==event.data.importTicket)return;
  formationImport=null;
  if(!pending.legacy){state.formationPath=pending.path;state.formationHash=pending.hash;}
  else notice('旧配置から読み込みました。保存先は ./'+FORMATION_CSV_PATH+' です。');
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
 modal('編成CSVを保存',`<p>保存先：<code>./${FORMATION_CSV_PATH}</code></p><p class="muted">同名ファイルがある場合は、確認後にバックアップして更新します。</p>`,async()=>{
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
function ensureQuestStatus(doc,enemyId){
 if(!doc.enemy_status||typeof doc.enemy_status!=='object'||Array.isArray(doc.enemy_status))doc.enemy_status={};
 const id=String(enemyId);
 if(!Object.hasOwn(doc.enemy_status,id))doc.enemy_status[id]={animationeffect:0};
 return doc.enemy_status[id];
}
function questStatusMissingKeys(status){
 return QUEST_STATUS_FIELDS.filter(([key])=>!status||status[key]===undefined||status[key]===null||(typeof status[key]==='string'&&!status[key].trim())).map(([key])=>key);
}
function questStatusReferences(doc){
 const ids=new Set();
 for(const [name,wave] of Object.entries(doc)){
  if(!/^wave\d+$/.test(name))continue;
  const placement=wave?.placement||{};
  const enemies=placement.mode==='fixed'?Object.values(placement.slots||{}):placement.mode==='auto'?(placement.candidates||[]):[];
  for(const enemy of enemies)if(Number.isSafeInteger(enemy?.id)&&enemy.id>=0)ids.add(String(enemy.id));
 }
 return ids;
}
function openQuestStatusIndex(){
 const doc=state.doc?.data;if(!doc)return;
 const refs=questStatusReferences(doc);
 const ids=new Set([...Object.keys(doc.enemy_status||{}),...refs]);
 const sorted=[...ids].sort((a,b)=>a.localeCompare(b,'ja',{numeric:true}));
 const content=`<div class="toolbar"><input id="quest-status-search" placeholder="敵IDで検索" aria-label="敵ID検索">${button('新しい敵IDを登録','quest-status-new','secondary mini')}</div><div class="select-list quest-status-index">${sorted.map(id=>`<div class="quest-status-index-item" data-status-entry="${esc(id)}"><button class="list-item" type="button" data-status-id="${esc(id)}"><strong>Enemy ${esc(id)}</strong><small>${Object.hasOwn(doc.enemy_status||{},id)?'Gold: '+esc(doc.enemy_status[id]?.gold??'未入力')+(questStatusMissingKeys(doc.enemy_status[id]).length?' / 未入力'+questStatusMissingKeys(doc.enemy_status[id]).length+'件':' / 入力済み'):'未登録'}${refs.has(id)?' / Waveで使用中':' / 未使用'}</small></button>${!refs.has(id)&&Object.hasOwn(doc.enemy_status||{},id)?button('削除','quest-status-delete','danger mini',`data-status-delete="${esc(id)}"`):''}</div>`).join('')||'<div class="blank">敵ステータスは未登録です。</div>'}</div>`;
 modal('敵ステータス',content,null,'閉じる');
 const host=$('#modal-host');host.querySelector('.dialog').classList.add('quest-status-dialog');
 host.querySelector('[data-action=quest-status-new]').onclick=()=>{
  askText('敵ステータスを追加','敵ID','9001',value=>{
   if(!/^(0|[1-9]\d*)$/.test(value)||Number(value)>4294967295){notice('敵IDの形式が不正です。',true);return false}
   if(Object.hasOwn(state.doc.data.enemy_status||{},value)){notice('登録済みの敵IDです。',true);return false}
   changeDoc(doc=>ensureQuestStatus(doc,Number(value)));renderQuest();openQuestStatusEditor(value);return true;
  });
 };
 host.querySelectorAll('[data-status-id]').forEach(node=>node.onclick=()=>openQuestStatusEditor(node.dataset.statusId));
 host.querySelector('#quest-status-search').oninput=e=>{const q=e.target.value.trim();host.querySelectorAll('[data-status-entry]').forEach(node=>{node.hidden=!node.dataset.statusEntry.includes(q)})};
 host.querySelectorAll('[data-status-delete]').forEach(node=>node.onclick=()=>{
  const id=node.dataset.statusDelete;
  askConfirm('未使用ステータスを削除',`Enemy ${id} のステータス定義を削除します。`,()=>{
   if(questStatusReferences(state.doc.data).has(id)){notice('Waveで使用中の敵ステータスは削除できません。',true);return false}
   changeDoc(doc=>{delete doc.enemy_status[id]});renderQuest();return true;
  });
 });
}
const QUEST_ATTRIBUTES=[['斬',0],['突',1],['打',2],['遠',3]];
const QUEST_STATUS_FIELDS=[
 ['attribute','属性','attribute'],['hp','HP','number'],['attack','攻撃','number'],
 ['defense','防御','number'],['speed','速度','speed'],
 ['skill1','スキル1','identifier'],['skill2','スキル2','identifier'],
 ['gold','Gold（敵1体）','gold'],['objecttype','敵分類 (objecttype)','objecttype'],['animationeffect','攻撃演出番号 (animationeffect)','animationeffect']
];
function questStatusFieldHTML(key,label,kind,existing,inline=false){
 const value=existing===undefined||existing===null?'':String(existing);
 const identifier=inline?`data-inline-status="${key}"`:`id="quest-status-${key}" data-status-field="${key}"`;
 if(kind==='objecttype'||kind==='bosstype'){
  const choices=kind==='objecttype'?[["","未分類（保存不可）"],[0,"通常敵 (0)"],[1,"richbox (1)"],[2,"poorbox (2)"]]:[[0,"通常 (0)"],[1,"通常 (1)"],[2,"人型ボス (2)"],[3,"大型ボス (3)"]];
  const options=choices.map(([code,name])=>`<option value="${esc(code)}" ${String(code)===value?'selected':''}>${esc(name)}</option>`).join('');
  const unknown=!choices.some(([code])=>String(code)===value);
  return `<select ${identifier} aria-label="${esc(label)}">${unknown?`<option value="${esc(value)}" selected>不正値 ${esc(value)}</option>`:''}${options}</select>`;
 }
 if(kind==='animationeffect')return `<input ${identifier} type="text" inputmode="numeric" value="${esc(value)}" placeholder="未解決は0" aria-label="${esc(label)}">`;
 if(kind==='attribute'){
  const options=QUEST_ATTRIBUTES.map(([name,code])=>`<option value="${code}" ${value===String(code)?'selected':''}>${name}</option>`).join('');
  const unknown=value!==''&&!QUEST_ATTRIBUTES.some(([,code])=>String(code)===value);
  return `<select ${identifier} aria-label="${esc(label)}" required><option value="" ${value===''?'selected':''}>選択してください</option>${unknown?`<option value="${esc(value)}" selected>未対応コード ${esc(value)}</option>`:''}${options}</select>`;
 }
 if(kind==='speed'){
  const codes=state.questSpeedCodes.entries||[];
  const options=codes.map(entry=>`<option value="${esc(entry.value)}" ${value===String(entry.value)?'selected':''}>${esc(entry.label)}</option>`).join('');
  const unknown=value!==''&&!codes.some(entry=>String(entry.value)===value);
  const unknownOption=unknown?`<option value="${esc(value)}" selected>未定義（内部値 ${esc(value)}）</option>`:'';
  return `<select ${identifier} aria-label="${esc(label)}" required><option value="" ${value===''?'selected':''}>${codes.length?'選択してください':'速度ランクを取得できません'}</option>${unknownOption}${options}</select>`;
 }
 const numeric=kind==='number'||kind==='gold';
 const type=numeric?'number':'text',extra=numeric?(kind==='gold'?'min="0" max="4294967295" step="1"':'min="0" step="any"'):'';
 return `<input ${identifier} type="${type}" value="${esc(value)}" ${extra} required autocomplete="off" aria-label="${esc(label)}">`;
}
function parseQuestRewardCount(raw){
 const text=String(raw).trim();
 if(!/^[1-9]\d{0,15}$/.test(text)||!Number.isSafeInteger(Number(text)))throw Error(`個数は1～${Number.MAX_SAFE_INTEGER}の整数で指定してください。`);
 return Number(text);
}
function parseQuestStatusValue(key,kind,raw){
 const value=kind==='identifier'?raw:raw.trim();
 if(kind==='animationeffect'||kind==='bosstype'||kind==='objecttype'){
  if(value===''&&kind!=='objecttype')return 0;
  const [min,max]=kind==='animationeffect'?[-2147483648,2147483647]:[0,kind==='bosstype'?3:2];
  if(!/^-?(0|[1-9][0-9]*)$/.test(value)||!Number.isSafeInteger(Number(value))||Number(value)<min||Number(value)>max)throw Error(`${key}は${min}～${max}の整数（必須）です。`);
  return Number(value);
 }
 if(!value.trim())throw Error(`${key}は必須です。未入力の項目を入力してください。`);
 if(kind==='attribute'){
  if(!/^[0-3]$/.test(value))throw Error('属性は斬・突・打・遠から選択してください。');
  return Number(value);
 }
 if(kind==='speed'){
  if(!/^(0|[1-9]\d*)$/.test(value)||Number(value)>4294967295)throw Error('速度の内部値が不正です。');
  const known=state.questSpeedCodes.entries||[];
  if(known.length&&!known.some(code=>code.value===Number(value)))throw Error('速度はSS9(0)～F-(32)の33段階から選択してください。');
  return Number(value);
 }
 if(kind==='gold'){
  if(!/^(0|[1-9]\d*)$/.test(value)||Number(value)>4294967295)throw Error('Goldは0～4294967295の整数を指定してください。');
  return Number(value);
 }
 if(kind==='number'){
  const parsed=Number(value);
  if(!Number.isFinite(parsed)||parsed<0||!Number.isFinite(Math.fround(parsed)))throw Error(`${key}は0以上の有限数値を指定してください。`);
  return parsed;
 }
 const id=questSkillIdForComparison(value);
 return id===null?value:id;
}
function questSkillIdForComparison(value){
 const text=String(value);return text===text.trim()&&/^(0|[1-9][0-9]{0,9})$/.test(text)&&Number(text)<4294967295?Number(text):null;
}
function duplicateQuestSkillIds(first,second){const id=questSkillIdForComparison(first);return id!==null&&id!==0&&id===questSkillIdForComparison(second);}
function openQuestStatusEditor(enemyId){
 const doc=state.doc?.data;if(!doc)return;
 const current=doc.enemy_status?.[enemyId];
 const status=current&&typeof current==='object'&&!Array.isArray(current)?current:{};
 const missing=questStatusMissingKeys(status);
 const initialValues={};
 const fields=QUEST_STATUS_FIELDS.map(([key,label,kind])=>
  `<div class="field"><label for="quest-status-${key}">${esc(label)} <span aria-label="必須">*</span></label>${questStatusFieldHTML(key,label,kind,status[key])}</div>`
 ).join('');
 const content=`<div class="field-row">${field('quest-status-enemy-id','敵ID',enemyId,'text','readonly')}</div>${missing.length?`<div class="notice" role="status">必須項目が${missing.length}件未入力です。すべて入力すると保存できます。</div>`:''}<div class="quest-status-fixed-fields">${fields}</div><p class="muted">Skill IDは0（未所持）または1～4294967294。編集用文字列は保持し、公開時は正規10進IDのみ解決します。</p>`;
 modal(`敵 ${enemyId} のステータス`,content,host=>{
  const updated={};
  for(const [key,label,kind] of QUEST_STATUS_FIELDS){
   const node=host.querySelector(`#quest-status-${key}`);
   try{const parsed=parseQuestStatusValue(label,kind,node.value);updated[key]=kind==='identifier'&&typeof status[key]==='string'&&status[key].trim()&&initialValues[key]===node.value?status[key]:parsed}catch(error){node.focus();throw error;}
  }
  if(duplicateQuestSkillIds(updated.skill1,updated.skill2))throw Error('Skill1とSkill2に同一の非ゼロIDを指定できません。');
  changeDoc(data=>{if(!data.enemy_status)data.enemy_status={};data.enemy_status[enemyId]=updated});
  renderQuest();return true;
 },'設定を反映');
 const host=$('#modal-host');host.querySelector('.dialog').classList.add('quest-status-dialog');
 for(const [key] of QUEST_STATUS_FIELDS)initialValues[key]=host.querySelector(`#quest-status-${key}`).value;
}

// Generates only existing Quest schema fields. Preview never writes a file.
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

function renderQuest(){const d=state.doc?.data;if(!d)return;const waves=Object.keys(d).filter(k=>/^wave\d+$/.test(k)).sort((a,b)=>num(a.slice(4))-num(b.slice(4)));if(!waves.includes(state.questWave))state.questWave=waves[0];const w=d[state.questWave]||{placement:{mode:'fixed',slots:{}}};const p=w.placement||{};const mode=p.mode||'fixed';const enemies=mode==='fixed'?(p.slots||{}):Object.fromEntries((p.candidates||[]).map((x,i)=>[i,x]));
 $('#editor').innerHTML=docToolbar('quest')+`<p class="muted">初回クリア報酬：${Array.isArray(d.clear_rewards)?d.clear_rewards.length+'明細':'未定義（初回クリア報酬で設定）'}</p><div class="field-row"><div class="field" style="max-width:210px"><label>ウェーブ</label><select id="quest-wave">${opt(waves,state.questWave)}</select></div>${button('ウェーブ追加','quest-add-wave')}${button('複製','quest-copy-wave','ghost mini')}${button('前へ','quest-wave-up','ghost mini')}${button('後へ','quest-wave-down','ghost mini')}${button('ウェーブ削除','quest-delete-wave','danger')}${button('敵ステータス','quest-status-index','secondary mini')}${button('アイテムマスタ（CSV）','quest-catalogs','ghost mini')}${button('Drop一括編集','quest-bulk-drop','secondary mini')}</div><div class="field-row"><span class="muted">配置方法</span><select id="quest-mode"><option value="fixed" ${mode==='fixed'?'selected':''}>固定配置</option><option value="auto" ${mode==='auto'?'selected':''}>自動配置</option></select></div><div class="split"><div><h3>3×3配置（奥 → 手前）</h3>${mode==='fixed'?`<div class="grid-board" id="quest-grid">${[9,8,7,6,5,4,3,2,1].map(slot=>{const owner=Object.entries(p.slots||{}).find(([k,v])=>Number(k)===slot||v.multi?.includes(slot));return `<button class="grid-tile ${owner?'active':''}" data-quest-slot="${slot}"><strong>${slot}</strong><span>${owner?'Enemy '+esc(owner[1].id):'＋ 配置'}</span></button>`}).join('')}</div><p class="muted">空マスをクリックしてEnemy IDを追加できます。</p>`:`<div class="field-row">${field('auto-min','最小出現数',p.min_count??1,'number','min=1')}${field('auto-max','最大出現数',p.max_count??1,'number','min=1')}</div><p class="muted">自動配置は出現候補を管理します。配置マスは確定しません。</p>`}</div><div><div class="panel-heading"><h3>敵とドロップ</h3>${mode==='auto'?button('敵候補を追加','quest-add-candidate','secondary mini'):''}</div><div id="quest-enemy-list" class="select-list">${Object.entries(enemies).map(([key,enemy])=>`<button class="list-item ${state.questEnemyKey===key?'active':''}" data-enemy="${esc(key)}">${mode==='fixed'?'Slot '+esc(key):'候補 '+(Number(key)+1)} — Enemy ${esc(enemy.id)}<small>Drop: ${Object.keys(enemy.drop||{}).length}件 ${esc(questEnemySpritePath(enemy.id).split('/').pop()||'素材なし')}</small></button>`).join('')||'<div class="blank">敵がありません。</div>'}</div><div id="quest-enemy-editor"></div></div></div><div id="quest-findings">${findingsHTML(state.doc.findings||[])}</div>`;
 wireDocToolbar();$('[data-action=quest-clear-rewards]').onclick=openQuestClearRewards;$('[data-action=quest-status-index]').onclick=()=>openQuestStatusIndex();$('[data-action=quest-catalogs]').onclick=()=>attempt(openQuestCatalogs);$('[data-action=quest-bulk-drop]').onclick=()=>attempt(openQuestBulkDrop);$('#quest-wave').onchange=e=>{state.questWave=e.target.value;state.questEnemyKey=null;renderQuest()};
 $('[data-action=quest-add-wave]').onclick=()=>{const next=Math.max(0,...waves.map(x=>Number(x.slice(4))))+1;changeDoc(doc=>{doc[`wave${next}`]={placement:{mode:'fixed',slots:{}}}});state.questWave=`wave${next}`;renderQuest()};
 const renumberWaves=(doc,ordered)=>{const copies=ordered.map(name=>clone(doc[name]));for(const name of Object.keys(doc).filter(k=>/^wave\d+$/.test(k)))delete doc[name];copies.forEach((wave,i)=>doc['wave'+(i+1)]=wave)};
 $('[data-action=quest-copy-wave]').onclick=()=>{const index=waves.indexOf(state.questWave);changeDoc(doc=>{const order=[...waves];const snapshot=clone(doc[state.questWave]);renumberWaves(doc,order);const list=Object.keys(doc).filter(k=>/^wave\d+$/.test(k)).sort((a,b)=>num(a.slice(4))-num(b.slice(4))).map(name=>doc[name]);list.splice(index+1,0,snapshot);for(const name of Object.keys(doc).filter(k=>/^wave\d+$/.test(k)))delete doc[name];list.forEach((value,i)=>doc['wave'+(i+1)]=value)});state.questWave='wave'+(index+2);state.questEnemyKey=null;renderQuest()};
 for(const [action,delta] of [['quest-wave-up',-1],['quest-wave-down',1]]){
  const buttonNode=$(`[data-action=${action}]`);buttonNode.disabled=waves.indexOf(state.questWave)+delta<0||waves.indexOf(state.questWave)+delta>=waves.length;
  buttonNode.onclick=()=>{const i=waves.indexOf(state.questWave),j=i+delta;if(j<0||j>=waves.length)return;
   changeDoc(doc=>{const order=[...waves];[order[i],order[j]]=[order[j],order[i]];renumberWaves(doc,order)});state.questWave='wave'+(j+1);state.questEnemyKey=null;renderQuest()};
 }
 $('[data-action=quest-delete-wave]').onclick=()=>askConfirm('Waveを削除',`${state.questWave}を削除します。`,()=>{
  const deletedIndex=waves.indexOf(state.questWave),remaining=waves.filter(w=>w!==state.questWave);
  changeDoc(doc=>{
   if(remaining.length)renumberWaves(doc,remaining);
   else{for(const k of Object.keys(doc).filter(k=>/^wave\d+$/.test(k)))delete doc[k];
    doc.wave1={placement:{mode:'fixed',slots:{}}};}
  });
  state.questWave='wave'+Math.max(1,Math.min(deletedIndex+1,remaining.length));
  state.questEnemyKey=null;renderQuest();return true;
 });
 $('#quest-mode').onchange=e=>{const next=e.target.value;e.target.value=mode;askConfirm('配置方法を変更','配置方式を切り替えると、現在のWaveの敵設定が初期化されます。',()=>{changeDoc(doc=>doc[state.questWave].placement=next==='fixed'?{mode:'fixed',slots:{}}:{mode:'auto',min_count:1,max_count:1,candidates:[]});state.questEnemyKey=null;renderQuest()})};
 if(mode==='fixed'){$('#quest-grid').querySelectorAll('[data-quest-slot]').forEach(b=>b.onclick=()=>{const key=b.dataset.questSlot;const owner=Object.entries(p.slots||{}).find(([k,v])=>k===key||v.multi?.includes(Number(key)));if(owner){state.questEnemyKey=owner[0];renderQuest();return}openQuestEnemySelection('fixed',key,true)})}
 else{
  $('#auto-min').onchange=e=>{changeDoc(doc=>doc[state.questWave].placement.min_count=int(e.target.value,1));renderQuest()};
  $('#auto-max').onchange=e=>{changeDoc(doc=>doc[state.questWave].placement.max_count=int(e.target.value,1));renderQuest()};
  $('[data-action=quest-add-candidate]').onclick=()=>openQuestEnemySelection('auto',null,true)}
 $('#quest-enemy-list').querySelectorAll('[data-enemy]').forEach(b=>b.onclick=()=>{state.questEnemyKey=b.dataset.enemy;renderQuest()});
 renderQuestEnemy(mode,enemies[state.questEnemyKey]);}
function questEnemySpritePath(enemyId){
 const entry=(state.questEnemies.entries||[]).find(item=>item.id===Number(enemyId));
 return entry?.path||'';
}
async function updateQuestSprite(enemyId){
 const image=$('#quest-sprite-preview'),path=questEnemySpritePath(enemyId);
 if(!image)return;
 if(!path){image.removeAttribute('src');image.hidden=true;return}
 try{
  const uri=await bridgeImage(`/api/quest/sprite?path=${encodeURIComponent(path)}&frame=0`);
  if(image.isConnected&&image.dataset.enemyId===String(enemyId)){
   image.src=uri;image.hidden=false;
  }
 }catch(error){
  if(image.isConnected&&image.dataset.enemyId===String(enemyId))image.hidden=true;
  notice('スプライトを表示できません: '+error.message,true);
 }
}
async function openQuestCatalogs(){
 const catalogue=await api('/api/quest/item-master-files');
 const paths=catalogue.files||[];
 if(!paths.length){notice('assets/ または out/ 内にCSVがありません。',true);return;}
 const selected=state.questItemMaster?.found?state.questItemMaster.path:'';
 modal('アイテムマスタ（CSV）を読み込む',`<div class="field"><label for="quest-master-file">CSVファイル</label><select id="quest-master-file">${paths.map(f=>`<option value="${esc(f.path)}" ${f.path===selected?'selected':''}>${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{
  const path=host.querySelector('#quest-master-file').value;
  const result=await api('/api/quest/item-master'+(path?'?path='+encodeURIComponent(path):''));
  state.questItemMaster=result;
  const referenced=await api('/api/quest/references',{document:state.doc.data,path:state.doc.path,item_master_path:result.path});
  const errors=referenced.findings.filter(f=>f.severity==='reference_error');
  notice(`アイテムCSV ${Object.keys(result.items).length}件を読み込みました。参照エラー ${errors.length}件。`);
  renderQuest();return true;
 },'読み込み');
}
const QUEST_ITEM_PICKER_PAGE_SIZE=250,QUEST_ENEMY_PICKER_PAGE_SIZE=350;
function pickerPagerMarkup(){return `<div class="ux-picker-pager"><span data-picker-count role="status"></span>${button('前へ','picker-prev','ghost mini')}${button('次へ','picker-next','ghost mini')}</div>`;}
function wirePagedPicker(input,list,entries,pageSize,markup,onChoose){
 const pager=list.parentElement.querySelector('.ux-picker-pager');
 const previous=pager.querySelector('[data-action=picker-prev]'),next=pager.querySelector('[data-action=picker-next]');
 let page=0;
 function draw(){
  const found=entries.filter(([id,name])=>matchesSearch(`${id} ${name}`,input.value));
  const totalPages=Math.max(1,Math.ceil(found.length/pageSize));page=Math.min(page,totalPages-1);const start=page*pageSize;
  pager.querySelector('[data-picker-count]').textContent=`${found.length?start+1:0}～${Math.min(start+pageSize,found.length)} / ${found.length}件`;
  previous.disabled=page===0;next.disabled=page>=totalPages-1;
  list.innerHTML=found.slice(start,start+pageSize).map(markup).join('')||'<div class="blank">一致する候補がありません。</div>';
  list.querySelectorAll('button').forEach(b=>b.onclick=()=>onChoose(b));list.scrollTop=0;
 }
 previous.onclick=()=>{page--;draw();if(previous.disabled)next.disabled?input.focus():next.focus();};
 next.onclick=()=>{page++;draw();if(next.disabled)previous.focus();};
 input.oninput=()=>{page=0;draw();};
 input.onkeydown=e=>{if(e.isComposing)return;if(e.key==='ArrowDown'){const first=list.querySelector('button');if(first){e.preventDefault();first.focus();}}};
 list.onkeydown=e=>{if(e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;const rows=[...list.querySelectorAll('button')],index=rows.indexOf(e.target);if(index<0)return;const target=e.key==='ArrowUp'?(rows[index-1]||input):e.key==='ArrowDown'?(rows[index+1]||(!next.disabled?next:rows[index])):e.key==='Home'?rows[0]:e.key==='End'?rows.at(-1):null;if(target){e.preventDefault();target.focus();}};
 draw();
}
function openQuestItemPicker(mode,key){
 const master=state.questItemMaster;
 if(!master?.found){notice('アイテムCSVが未読み込みです。',true);return}
 const entries=Object.entries(master.items||{}).sort((a,b)=>Number(a[0])-Number(b[0]));
 modal('アイテムマスタから選択',`<div class="field"><label for="quest-search-item">アイテムID・名前で検索</label><input id="quest-search-item" autofocus></div>${pickerPagerMarkup()}<div id="quest-master-list" class="select-list scene-group-members"></div>`,null,'閉じる');
 const host=$('#modal-host'),input=host.querySelector('#quest-search-item'),list=host.querySelector('#quest-master-list');
 wirePagedPicker(input,list,entries,QUEST_ITEM_PICKER_PAGE_SIZE,([id,name])=>`<button type="button" class="list-item" data-item-id="${esc(id)}">${esc(id)}　${esc(name)}</button>`,button=>{
   const itemId=button.dataset.itemId;
   changeDoc(doc=>{const p=doc[state.questWave].placement;
    const enemy=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];
    if(!Object.hasOwn(enemy.drop,itemId))enemy.drop[itemId]={probability:.5,count:1};
   });
   closeDialog();renderQuest();
 });
}
async function openQuestBulkDrop(){
 if(!state.doc)return;
 modal('Drop重みの一括編集',`<div class="field-row"><div class="field"><label>対象</label><select id="bulk-scope"><option value="wave">現在のWave</option><option value="quest">全Wave</option></select></div>${field('bulk-item','Item ID（空欄は全既存Drop）','')}</div>
  <div class="field-row">${field('bulk-percent','重み（×100）','50')}${field('bulk-count','新規追加時の個数','1','number','min="1"')}</div>
  <div class="scene-checks"><label><input type="checkbox" id="bulk-add"> Item IDが無い敵へ追加</label></div>
  <div id="bulk-preview" class="notice">「対象を確認」で変更件数を確認してください。</div>
  <button class="btn mini secondary" id="bulk-plan" type="button">対象を確認</button>`,async host=>{
   const request={document:state.doc.data,scope:host.querySelector('#bulk-scope').value,wave:state.questWave,
    item_id:host.querySelector('#bulk-item').value,percentage:host.querySelector('#bulk-percent').value,
    count:host.querySelector('#bulk-count').value,add_missing:host.querySelector('#bulk-add').checked};
   const result=await api('/api/quest/drop-batch',{...request,apply:true});
   changeDoc(doc=>{Object.keys(doc).forEach(k=>delete doc[k]);Object.assign(doc,result.document)});
   renderQuest();notice(`${result.total}件のDropを変更しました。`);return true;
  },'変更する');
 const host=$('#modal-host');
 host.querySelector('#bulk-plan').onclick=()=>attempt(async()=>{
  const request={document:state.doc.data,scope:host.querySelector('#bulk-scope').value,wave:state.questWave,
   item_id:host.querySelector('#bulk-item').value,percentage:host.querySelector('#bulk-percent').value,
   count:host.querySelector('#bulk-count').value,add_missing:host.querySelector('#bulk-add').checked};
  const result=await api('/api/quest/drop-batch',request);
  const sample=result.changes.slice(0,10).map(x=>`${x.wave} / ${x.placement} / Item ${x.item_id}: ${x.action}`).join('、');
  host.querySelector('#bulk-preview').textContent=`${result.total}件の変更対象：${sample}${result.total>10?' ほか':''}`;
 });
}
function openQuestPasteDrops(mode,key){
 modal('DropのTSV貼り付け',`<p class="muted">1行：Item ID、重み（×100）、個数。タブ区切りで入力してください。</p><div class="field"><textarea id="quest-paste-text" rows="8" placeholder="301\t50\t1"></textarea></div><div class="scene-checks"><label><input id="quest-paste-replace" type="checkbox"> 現在のDropを置き換える</label></div>`,host=>{
  const lines=host.querySelector('#quest-paste-text').value.trim().split(/\r?\n/);
  if(!lines.length||lines.length>1000)throw Error('1〜1000行で指定してください。');
  const parsed={},seen=new Set();
  for(const [i,line] of lines.entries()){
   const cols=line.split(/\t/).map(x=>x.trim());if(cols.length!==3||!/^[1-9]\d*$/.test(cols[0])||Number(cols[0])>4294967295)throw Error(`${i+1}行目: Item IDの形式が不正です。`);
   if(seen.has(cols[0]))throw Error(`${i+1}行目: Item IDが重複しています。`);
   seen.add(cols[0]);const rate=Number(cols[1]),count=parseQuestRewardCount(cols[2]);
   if(!Number.isFinite(rate)||rate<0||rate>100||!Number.isSafeInteger(count)||count<1)throw Error(`${i+1}行目: 重みまたは個数の形式が不正です。`);
   parsed[cols[0]]={probability:rate/100,count};
  }
  changeDoc(doc=>{const p=doc[state.questWave].placement,enemy=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];
   enemy.drop=host.querySelector('#quest-paste-replace').checked?parsed:{...enemy.drop,...parsed};});
  renderQuest();return true;
 },'貼り付け');
}

function questStatusInlineFields(enemyId){
 const status=state.doc.data.enemy_status?.[enemyId]||{};
 return `<div class="quest-inline-status">${QUEST_STATUS_FIELDS.map(([key,label,kind])=>
  `<label class="quest-inline-field"><span>${esc(label)} <span class="req">必須</span></span>${questStatusFieldHTML(key,label,kind,status[key],true)}</label>`
 ).join('')}</div>`;
}
// Enemy candidates are discovered from mini_<ID>_l.ExportJson files, never JSON masters.
function openQuestEnemySelection(mode,key,creating){
 const names=new Map();
 for(const entry of state.questEnemies.entries||[])names.set(String(entry.id),entry.name||'');
 const entries=[...names].sort((a,b)=>Number(a[0])-Number(b[0]));
 const html=`<div class="field"><label for="quest-pick-search">敵ID・素材名で検索</label><input id="quest-pick-search" placeholder="敵を検索" autofocus></div>${pickerPagerMarkup()}
  <div class="select-list quest-enemy-picker" id="quest-pick-list"></div>
  ${entries.length===0?'<p class="notice">敵素材がありません。assets/image/character/sprite/内のmini_&lt;ID&gt;_l.ExportJsonを確認してください。</p>':''}`;
 modal('敵を選択',html,null,'閉じる');
 const host=$('#modal-host'),input=host.querySelector('#quest-pick-search'),list=host.querySelector('#quest-pick-list');
 wirePagedPicker(input,list,entries,QUEST_ENEMY_PICKER_PAGE_SIZE,([id,name])=>`<button type="button" class="list-item" data-pick-enemy="${esc(id)}"><strong>${esc(id)}</strong> <small>${esc(name)}</small></button>`,button=>{
   const enemyId=Number(button.dataset.pickEnemy);
   changeDoc(doc=>{const placement=doc[state.questWave].placement;
    if(creating){
     if(mode==='fixed')placement.slots[key]={id:enemyId,multi:[],drop:{},bosstype:0};
     else placement.candidates.push({id:enemyId,drop:{},bosstype:0});
    }else{(mode==='fixed'?placement.slots[key]:placement.candidates[Number(key)]).id=enemyId;}
    ensureQuestStatus(doc,enemyId);
   });
   if(creating)state.questEnemyKey=mode==='fixed'?String(key):String(state.doc.data[state.questWave].placement.candidates.length-1);
   closeDialog();renderQuest();
 });
}
function renderQuestEnemy(mode,enemy){const target=$('#quest-enemy-editor');if(!enemy){target.innerHTML='<div class="notice" style="margin-top:12px">敵を選択すると詳細を編集できます。</div>';return}const key=state.questEnemyKey;target.innerHTML=`<hr class="item-separator"><h3>選択中の敵：${esc(key)}</h3><div class="field-row">${field('enemy-id','敵ID',enemy.id,'text','readonly')}${button('敵を選択','quest-change-enemy','secondary mini')}${button('削除','quest-remove-enemy','danger mini')}</div><div class="quest-sprite-bar"><strong>キャラクター表示</strong><span class="muted">${esc(questEnemySpritePath(enemy.id).split('/').pop()||'対応する素材なし')}</span><img id="quest-sprite-preview" data-enemy-id="${esc(enemy.id)}" alt="敵のアニメーション参照画像" hidden></div><div class="quest-status-summary"><div class="field-row">${questStatusInlineFields(String(enemy.id))}</div><span class="muted">${state.doc.data.enemy_status?.[String(enemy.id)]?(questStatusMissingKeys(state.doc.data.enemy_status[String(enemy.id)]).length?'必須項目を入力してください':'共通ステータスを参照'):'enemy_statusが未登録です'}</span></div><div class="field"><label for="quest-status-bosstype">配置別 bosstype（1～3はボス確定Drop）</label>${questStatusFieldHTML('bosstype','bosstype','bosstype',enemy.bosstype)}</div>${mode==='fixed'?`<h3>追加占有マス</h3><div class="quest-multi-grid">${Array.from({length:9},(_,i)=>i+1).map(slot=>{const occupied=Object.entries(state.doc.data[state.questWave].placement.slots).some(([owner,val])=>owner!==key&&(Number(owner)===slot||val.multi?.includes(slot)));return `<label class="quest-multi-cell"><input type="checkbox" data-multi-slot="${slot}" ${enemy.multi?.includes(slot)?'checked':''} ${Number(key)===slot||occupied?'disabled':''}><span>${slot}${occupied?' 使用中':''}</span></label>`}).join('')}</div>`:''}<h3>ドロップ候補</h3><p class="muted">重みは0～100（JSONは0～1）。通常枠は合計100未満なら不成立あり。ボス枠は正の重みから1件確定抽選します。</p><div class="toolbar">${button('TSV貼付','quest-paste-drop','ghost mini')}${button('アイテム一覧','quest-catalog-enemy','ghost mini')}</div><div class="table-scroll"><table><thead><tr><th>アイテムID / 名前</th><th>重み（×100）</th><th>個数</th><th></th></tr></thead><tbody>${Object.entries(enemy.drop||{}).map(([item,val])=>`<tr data-drop="${esc(item)}"><td><strong>${esc(item)}</strong><small class="quest-item-name">${esc(state.questItemMaster?.items?.[item] ?? (state.questItemMaster?.found?'マスタ未登録':'マスタ未読込'))}</small></td><td><input data-drop-field="probability" type="number" min="0" max="100" step="any" value="${esc(Number(val.probability)*100)}"></td><td><input data-drop-field="count" type="number" min="1" max="9007199254740991" step="1" value="${esc(val.count)}"></td><td>${button('削除','remove-drop','danger mini')}</td></tr>`).join('')}</tbody></table></div><div class="toolbar" style="margin-top:10px">${button('＋ ドロップ追加','quest-add-drop','secondary mini')}</div>`;
 $('[data-action=quest-change-enemy]').onclick=()=>openQuestEnemySelection(mode,key,false);
 target.querySelectorAll('[data-inline-status]').forEach(node=>node.onchange=()=>{
  try{
   const statusKey=node.dataset.inlineStatus;
   const schema=QUEST_STATUS_FIELDS.find(([name])=>name===statusKey);
   const value=parseQuestStatusValue(schema[1],schema[2],node.value);
   if(['skill1','skill2'].includes(statusKey)&&duplicateQuestSkillIds(value,state.doc.data.enemy_status?.[String(enemy.id)]?.[statusKey==='skill1'?'skill2':'skill1']))throw Error('Skill1とSkill2に同一の非ゼロIDを指定できません。');
   changeDoc(doc=>{ensureQuestStatus(doc,enemy.id)[statusKey]=value});
   node.setCustomValidity('');node.classList.remove('invalid');
   const warning=target.querySelector('[data-status-warning]');
   if(warning)warning.textContent=questStatusMissingKeys(state.doc.data.enemy_status[String(enemy.id)]).length?'必須項目を入力してください':'共通ステータスを参照';
  }catch(error){node.setCustomValidity(error.message);node.classList.add('invalid');notice(error.message,true)}
 });
 $('[data-action=quest-paste-drop]').onclick=()=>openQuestPasteDrops(mode,key);
 $('[data-action=quest-catalog-enemy]').onclick=()=>openQuestItemPicker(mode,key);
 updateQuestSprite(enemy.id);
 const mutateEnemy=fn=>changeDoc(doc=>{const p=doc[state.questWave].placement;const value=mode==='fixed'?p.slots[key]:p.candidates[Number(key)];fn(value,p)});
 const boss=target.querySelector('#quest-status-bosstype');boss.onchange=()=>{try{mutateEnemy(v=>{v.bosstype=parseQuestStatusValue('bosstype','bosstype',boss.value)});boss.setCustomValidity('');}catch(error){boss.setCustomValidity(error.message);notice(error.message,true);}};
 target.querySelectorAll('[data-multi-slot]').forEach(node=>node.onchange=()=>{const slot=Number(node.dataset.multiSlot);mutateEnemy(v=>{
  const slots=new Set(v.multi||[]);node.checked?slots.add(slot):slots.delete(slot);v.multi=[...slots].sort((a,b)=>a-b);
 });renderQuest()});
 $('[data-action=quest-remove-enemy]').onclick=()=>askConfirm('敵の削除','選択した敵をWaveから削除します。',()=>{changeDoc(doc=>{const p=doc[state.questWave].placement;if(mode==='fixed')delete p.slots[key];else p.candidates.splice(Number(key),1)});state.questEnemyKey=null;renderQuest()});
 target.querySelectorAll('[data-drop]').forEach(row=>{
  row.querySelectorAll('[data-drop-field]').forEach(i=>i.onchange=()=>{let count;try{if(i.dataset.dropField==='count')count=parseQuestRewardCount(i.value)}catch(error){notice(error.message,true);i.value=String(enemy.drop[row.dataset.drop].count);return}mutateEnemy(v=>{const drop=v.drop[row.dataset.drop];if(i.dataset.dropField==='probability')drop.probability=num(i.value)/100;else drop.count=count});renderQuest()});
  row.querySelector('[data-action=remove-drop]').onclick=()=>{mutateEnemy(v=>delete v.drop[row.dataset.drop]);renderQuest()}
 });
 $('[data-action=quest-add-drop]').onclick=()=>askText('Dropを追加','Item ID（追加後に名前を表示）','301',value=>{if(!/^[1-9]\d*$/.test(value)||Number(value)>4294967295)return notice('Item IDは1～4294967295の整数を指定してください。',true),false;if(enemy.drop[value])return notice('同じItem IDが登録されています。',true),false;mutateEnemy(v=>v.drop[value]={probability:.5,count:1});renderQuest();return true});
}
function renderScene(){SceneStudio.render()}
function motionDuration(motion){const a=state.motionAsset?.armatures?.[state.motionArmature]?.[motion];return Math.max(1,int(a?.duration,24))}
let toolsPreviewCore=null;
function toolsPreview(operation,input){
 if(!toolsPreviewCore){
  const bytes=Uint8Array.from(atob(window.__TOOLS_PREVIEW_WASM_B64__),c=>c.charCodeAt(0));
  toolsPreviewCore=new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
 }
 const core=toolsPreviewCore,bytes=new TextEncoder().encode(JSON.stringify({operation,input}));
 const ptr=core.tools_input(bytes.length);
 if(!ptr)throw Error('Tools preview input exceeds size limit');
 new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
 const length=core.tools_invoke();
 if(!length)throw Error('Tools preview result is empty');
 const result=JSON.parse(new TextDecoder().decode(new Uint8Array(core.memory.buffer,core.tools_output(),length)));
 if(!result.ok)throw Error(result.error);
 return result.data;
}
let motionIntervalInput='',motionIntervals=[],motionMarkerTicks=new Map();
function calcMotionIntervals(){
 const sequence=state.motion?.sequence;if(!sequence)return [];
 const durations=sequence.stages.map(motionDuration),input=JSON.stringify([sequence,durations]);
 if(input!==motionIntervalInput){
  motionIntervals=toolsPreview('motion.preview_intervals',{sequence,durations});
  motionIntervalInput=input;motionMarkerTicks.clear();
 }
 return motionIntervals;
}
function markerTick(marker,intervals){
 const interval=intervals.find(i=>i.stage_id===marker.when?.stage_id);if(!interval)return 0;
 const when=marker.when,key=JSON.stringify([when,interval.start,interval.end]);
 if(!motionMarkerTicks.has(key)){
  if(motionMarkerTicks.size>=4096)motionMarkerTicks.clear();
  motionMarkerTicks.set(key,toolsPreview('motion.preview_marker_tick',{when,interval}));
 }
 return motionMarkerTicks.get(key);
}
function stopMotion(){state.motionPlaying=false;if(state.motionTimer)cancelAnimationFrame(state.motionTimer);state.motionTimer=null}
async function loadMotion(key='normal_attack',character_id=''){
 const epoch=routeEpoch,ticket=++replacementTicket,previous=state.motion,before=JSON.stringify(previous);
 stopMotion();
 const result=await attempt(()=>api(`/api/motion?key=${encodeURIComponent(key)}&character_id=${encodeURIComponent(character_id)}`));
 if(!currentRoute(epoch,'motion')||ticket!==replacementTicket)return;
 if(!result){if(!$('#motion-preset'))showInitialLoadFailure('モーション設定を取得できませんでした。',()=>{view.innerHTML='<div class="blank">モーション設定を読み込んでいます。</div>';loadMotion(key,character_id);});return;}
 if(state.motion!==previous||JSON.stringify(previous)!==before){notice('読み込み中の編集内容を保持しました。',true);return;}
 state.motion=result;state.dirty=false;drawMotion();
}
function markMotionDirty(){state.dirty=true;const element=$('#motion-changed');if(element){element.textContent='未反映';element.className='badge warn'}updateMotionTimeline()}
function changeMotion(fn,redraw=true){const before=JSON.stringify([state.motion.sequence,state.motion.markers]);fn(state.motion.sequence,state.motion.markers);if(before===JSON.stringify([state.motion.sequence,state.motion.markers]))return;markMotionDirty();if(redraw)drawMotion()}
function processPendingMotionImage(){
 const image=$('#motion-preview');if(!image||state.motionImageLoading||!state.motionImageWanted)return;
 state.motionImageLoading=true;
 (async()=>{
  try{
   while(state.motionImageWanted){
    const path=state.motionImageWanted,epoch=routeEpoch;state.motionImageWanted=null;
    const uri=await bridgeImage(path);
    const target=$('#motion-preview');
    if(currentRoute(epoch,'motion')&&!state.motionImageWanted&&target&&target.isConnected)target.src=uri;
   }
  }catch(error){state.motionImageWanted=null;notice(error.message,true)}
  finally{state.motionImageLoading=false;if(state.motionImageWanted)processPendingMotionImage()}
 })();
}
function renderMotionAsset(motion,frame){
 const image=$('#motion-preview');if(!image)return;
 if(!state.motion?.preview_source||!state.motionArmature){
  state.motionImageWanted=null;image.removeAttribute('src');image.style.display='none';
  const placeholder=$('#motion-placeholder');if(placeholder)placeholder.hidden=false;return;
 }
 image.style.display='';const placeholder=$('#motion-placeholder');if(placeholder)placeholder.hidden=true;
 const path=`/api/motion/frame?motion=${encodeURIComponent(motion)}&frame=${Math.max(0,frame)}&armature=${encodeURIComponent(state.motionArmature)}&width=480&height=360`;
 state.motionImageWanted=path;
 processPendingMotionImage();
}
function motionAtTick(tick){const intervals=calcMotionIntervals();return intervals.find(i=>tick>=i.start&&tick<i.end)||intervals.findLast(i=>tick>=i.end)||intervals[0]}
function seekMotion(tick){if(!$('#play-tick')||!state.motion)return;state.motionTick=Math.max(0,Math.min(int(tick),Math.max(1,...calcMotionIntervals().map(i=>i.next))));$('#play-tick').textContent=`${state.motionTick}f`;const slider=$('#motion-range');if(slider)slider.value=state.motionTick;const interval=motionAtTick(state.motionTick);if(interval){renderMotionAsset(interval.motion,Math.max(0,Math.min(interval.duration-1,state.motionTick-interval.start)));const events=state.motion?.markers.filter(m=>markerTick(m,calcMotionIntervals())===state.motionTick).map(m=>m.label)||[];const label=$('#motion-preview-label');if(label)label.textContent=`${interval.motion} / ${state.motionTick-interval.start}f ${events.length?' — '+events.join(', '):''}`;}if(typeof MotionStage!=='undefined')MotionStage.draw();const playhead=$('#timeline-playhead');if(playhead){const total=Math.max(1,...calcMotionIntervals().map(i=>i.next));playhead.style.left=`${state.motionTick/total*100}%`}}
function seekMotionManual(tick){stopMotion();seekMotion(tick);}
function playMotion(){if(!$('#play-tick')||!state.motion)return;stopMotion();state.motionPlaying=true;let last=performance.now(),fraction=0;const frame=now=>{if(!state.motionPlaying)return;fraction+=(now-last)*60/1000;last=now;const step=Math.floor(fraction);fraction-=step;if(step){const end=Math.max(1,...calcMotionIntervals().map(i=>i.next));if(state.motionTick+step>end){seekMotion(0);stopMotion();return}seekMotion(state.motionTick+step)}state.motionTimer=requestAnimationFrame(frame)};state.motionTimer=requestAnimationFrame(frame)}
function motionEventOptions(){return EVENTS.map(x=>`<option value="${x}">${x}</option>`).join('')}
function drawMotion(){const m=state.motion;if(!m)return;const oldScreen=$('.motion-screen'),scrolls=oldScreen?[...oldScreen.querySelectorAll('.motion-main > div,.motion-main .table-scroll,.motion-events,.motion-events .table-scroll')].map(n=>[n.scrollTop,n.scrollLeft]):[];const seq=m.sequence,stages=seq.stages,intervals=calcMotionIntervals();const keys=m.keys||[];
 const toolbar=`<div class="motion-controls"><div class="field-row"><div class="field"><label>共通プリセット</label><select id="motion-preset">${opt(keys,m.key)}</select></div><div class="field"><label>キャラクターID（空欄＝共通）</label><input id="motion-character" list="motion-char-list" placeholder="共通設定" value="${esc(m.character_id||'')}"><datalist id="motion-char-list">${(m.character_ids||[]).map(id=>`<option value="${esc(id)}"></option>`).join('')}</datalist></div><div class="actions">${button('切り替え','motion-switch')}${button('複製','motion-new-preset','ghost')}</div></div><div class="toolbar"><span class="badge ${m.character_id?'warn':'ok'}">${m.character_id?'個別設定':'共通設定'}</span><span id="motion-changed" class="badge ${state.dirty?'warn':''}">${state.dirty?'未反映':'反映済み'}</span>${button('変更を反映','motion-commit')}${button('設定を採用','motion-approve','secondary')}${button('保存','motion-save-project','secondary')}${button('開く','motion-load-project','ghost')}${button('書き出す','motion-export','ghost')}</div></div>`;
 view.innerHTML='<section class="editor-page motion-screen">'+titleBar('モーション調整','')+toolbar+`<div class="split motion-main"><div><div class="panel"><div class="panel-heading"><h2>キャラクタープレビュー</h2></div><div class="toolbar motion-asset-bar">${button('素材を選択','motion-select-asset','secondary')}<select id="motion-armature" aria-label="骨格" ${!state.motionAsset?'disabled':''}>${opt(Object.keys(state.motionAsset?.armatures||{}),state.motionArmature)}</select><span class="muted" title="${esc(m.preview_source||'')}">${esc(m.preview_source?.split('/').pop()||'未選択')}</span></div><div class="preview-pane" style="margin:12px 0"><img id="motion-preview" alt="モーション再生画像"><span id="motion-placeholder" class="preview-placeholder">素材を選択してください</span><div class="info" id="motion-preview-label">素材未選択</div></div><div class="playback">${button('▶ 再生','motion-play','secondary mini')}${button('停止','motion-pause','ghost mini')}${button('−1f','motion-prev','ghost mini')}<span id="play-tick" class="playhead-count">0f</span>${button('+1f','motion-next','ghost mini')}</div><input id="motion-range" type="range" min="0" max="${Math.max(1,...intervals.map(i=>i.next))}" value="${Math.min(state.motionTick,Math.max(1,...intervals.map(i=>i.next)))}" style="width:100%;margin-top:9px"></div></div><div><div class="panel"><div class="panel-heading"><h2>モーション・待機・移動</h2><div class="actions">${button('自由編集へ切替','motion-custom','ghost mini')}${button('＋ モーション','motion-add-stage','secondary mini',seq.action!=='custom_sequence'?'disabled':'')}</div></div><div class="table-scroll"><table><thead><tr><th style="width:30px">#</th><th>モーション</th><th>長さ</th><th>終了後の待機</th><th>移動先 / 速度（px/f）</th><th>順序</th></tr></thead><tbody>${stages.map((motion,i)=>{const movement=seq.movement_after?.[i],isLast=i===stages.length-1;return `<tr data-stage="${i}"><td>${i+1}</td><td><select data-stage-field="motion" ${seq.action!=='custom_sequence'?'disabled':''}>${opt(MOTIONS,motion)}</select></td><td>${motionDuration(motion)}f${state.motionAsset?'':' <small>仮</small>'}</td><td><input type="number" min="0" data-stage-field="wait" value="${int(seq.wait_after_ticks?.[i])}" ${isLast?'disabled':''} aria-label="Motion後の待機フレーム"></td><td>${isLast?'<span class="muted">—</span>':`<label><input type="checkbox" data-stage-field="move" ${movement?'checked':''}> 移動</label>${movement?`<div class="field-row" style="gap:4px"><input style="width:66px" type="number" step="any" data-stage-field="target_x" value="${esc(movement.target[0])}" aria-label="移動先X"><input style="width:66px" type="number" step="any" data-stage-field="target_y" value="${esc(movement.target[1])}" aria-label="移動先Y"><input style="width:70px" type="number" min="0.01" step="any" data-stage-field="speed" value="${esc(movement.speed_px_per_tick)}" aria-label="移動速度"><select data-stage-field="start_on"><option value="motion_start" ${movement.start_on==='motion_start'?'selected':''}>開始時から</option><option value="motion_end" ${movement.start_on!=='motion_start'?'selected':''}>終了後から</option></select></div>`:''}`}</td><td><div class="actions">${button('↑','stage-up','ghost mini',i===0||seq.action!=='custom_sequence'?'disabled':'')}${button('↓','stage-down','ghost mini',isLast||seq.action!=='custom_sequence'?'disabled':'')}${button('×','stage-remove','danger mini',seq.action!=='custom_sequence'||stages.length<=1?'disabled':'')}</div></td></tr>`}).join('')}</tbody></table></div></div><div class="panel"><div class="panel-heading"><h2>タイムライン（60fps）</h2></div><div id="motion-timeline"></div></div></div></div><div class="panel motion-events"><div class="panel-heading"><h2>ボイス・ダメージ・演出</h2><div class="actions">${button('＋ ダメージ','motion-add-damage','secondary mini')}${button('＋ ボイス','motion-add-voice','secondary mini')}${button('＋ 種類を選択','motion-add-event','ghost mini')}</div></div><div class="table-scroll"><table><thead><tr><th>イベント / 名称</th><th>対象</th><th>基準モーション</th><th>基準</th><th>相対（f）</th><th>設定値</th><th>位置</th><th></th></tr></thead><tbody>${m.markers.map((event,index)=>{const when=event.when||{},mtype=event.type||'annotation';return `<tr data-event="${index}"><td><select data-event-field="type">${labeledOpt(EVENTS,mtype,EVENT_LABELS)}</select><input data-event-field="label" value="${esc(event.label||mtype)}" aria-label="イベント名"></td><td><select data-event-field="role">${labeledOpt(['attacker','defender'],event.target_role||'attacker',ROLE_LABELS)}</select></td><td><select data-event-field="stage_id">${seq.stage_ids.map((sid,i)=>`<option value="${esc(sid)}" ${sid===when.stage_id?'selected':''}>${i+1}. ${esc(seq.stages[i])}</option>`).join('')}</select></td><td><select data-event-field="anchor">${labeledOpt(['stage_start','stage_end'],when.anchor,ANCHOR_LABELS)}</select></td><td><input type="number" step="1" data-event-field="offset" value="${int(when.offset_ticks)}"></td><td><input data-event-field="identifier" value="${esc(event.settings?.voice_identifier||event.settings?.motion||'')}" placeholder="音声名 / モーション"></td><td><button class="btn ghost mini" data-action="event-seek">${markerTick(event,intervals)}f</button></td><td>${button('削除','event-delete','danger mini')}</td></tr>`}).join('')}</tbody></table></div>${m.issues.length?`<div class="notice warn" style="margin-top:12px">${esc(m.issues.slice(0,4).join(' / '))}</div>`:''}</div></section>`;
 wireMotion();updateMotionTimeline();if(typeof MotionStage!=='undefined')MotionStage.mount();seekMotion(state.motionTick);[...$('.motion-screen').querySelectorAll('.motion-main > div,.motion-main .table-scroll,.motion-events,.motion-events .table-scroll')].forEach((n,i)=>{if(scrolls[i]){n.scrollTop=scrolls[i][0];n.scrollLeft=scrolls[i][1];}});}
function updateMotionTimeline(){const holder=$('#motion-timeline');if(!holder)return;const spans=calcMotionIntervals(),total=Math.max(1,...spans.map(x=>x.next));const parts=[];for(const i of spans){parts.push(`<div class="timeline-segment" title="${esc(i.motion)}: ${i.start}–${i.end}f" style="flex:${i.duration}">${esc(i.motion)}<small> ${i.duration}f</small></div>`);if(i.moveEnd>i.end)parts.push(`<div class="timeline-segment gap" title="移動完了まで" style="flex:${i.moveEnd-i.end}">移動</div>`);if(i.wait)parts.push(`<div class="timeline-segment gap" style="flex:${i.wait}">待機 ${i.wait}f</div>`)}holder.innerHTML=`<div class="frame-ruler"><span>0f</span><span>${total}f</span></div><div class="timeline-track" id="motion-track" tabindex="0" aria-label="タイムライン。左右矢印で1フレーム、Shiftで10フレーム移動">${parts.join('')}${state.motion.markers.map((m,i)=>`<span class="timeline-marker" data-timeline-event="${i}" style="left:${Math.max(0,Math.min(100,markerTick(m,spans)/total*100))}%" title="${esc(m.label)}：${markerTick(m,spans)}f（ドラッグして調整）"></span>`).join('')}<div id="timeline-playhead" class="timeline-playhead"></div></div><div class="muted" style="margin-top:8px">${state.motion.markers.map((x,i)=>`<button type="button" class="tag motion-marker-label" data-motion-marker="${i}" title="クリックで位置へ移動・Shift+クリックで複数選択">${esc(x.label)} ${markerTick(x,spans)}f</button>`).join(' ')}</div>`;const slider=$('#motion-range');if(slider)slider.max=total;const track=$('#motion-track');if(track){
   const tickAt=e=>{const rect=track.getBoundingClientRect();return Math.round(Math.max(0,Math.min(1,(e.clientX-rect.left)/rect.width))*total)};
   let drag=null;
   track.onpointerdown=e=>{track.focus({preventScroll:true});stopMotion();const node=e.target.closest('[data-timeline-event]');if(!node){seekMotionManual(tickAt(e));return}
     e.preventDefault();e.stopPropagation();const index=Number(node.dataset.timelineEvent),marker=state.motion.markers[index];if(!marker)return;
     state.motionSelectedMarkerIds??=new Set();if(e.shiftKey){state.motionSelectedMarkerIds.has(marker.id)?state.motionSelectedMarkerIds.delete(marker.id):state.motionSelectedMarkerIds.add(marker.id)}
     else if(!state.motionSelectedMarkerIds.has(marker.id)){state.motionSelectedMarkerIds.clear();state.motionSelectedMarkerIds.add(marker.id)}
     const selected=state.motionSelectedMarkerIds.size?new Set(state.motionSelectedMarkerIds):new Set([marker.id]);
     drag={pointer:e.pointerId,start:tickAt(e),index,selected,moved:false};track.setPointerCapture(e.pointerId);
     track.querySelectorAll('[data-timeline-event]').forEach(el=>el.classList.toggle('chosen',selected.has(state.motion.markers[Number(el.dataset.timelineEvent)]?.id)));
   };
   track.onpointermove=e=>{if(!drag||e.pointerId!==drag.pointer)return;const delta=tickAt(e)-drag.start;drag.moved ||=delta!==0;
     track.querySelectorAll('[data-timeline-event]').forEach(el=>{const marker=state.motion.markers[Number(el.dataset.timelineEvent)];if(drag.selected.has(marker?.id)){
       const absolute=markerTick(marker,spans)+delta;el.style.left=Math.max(0,Math.min(100,absolute/total*100))+'%';el.title=`${marker.label}：${absolute}f（変更候補 ${delta>=0?'+':''}${delta}f）`;
     }});
   };
   track.onpointerup=e=>{if(!drag||e.pointerId!==drag.pointer)return;const data=drag;drag=null;
     const delta=tickAt(e)-data.start;
     if(data.moved&&delta!==0){changeMotion((seq,markers)=>{for(const marker of markers){if(data.selected.has(marker.id))marker.when.offset_ticks=int(marker.when.offset_ticks)+delta}})}
     else seekMotion(markerTick(state.motion.markers[data.index],spans));
   };
   track.onpointercancel=()=>{drag=null;updateMotionTimeline()};
   $('#motion-timeline').querySelectorAll('[data-motion-marker]').forEach(btn=>btn.onclick=()=>{const i=Number(btn.dataset.motionMarker);if(state.motion.markers[i])seekMotion(markerTick(state.motion.markers[i],calcMotionIntervals()))});
  }}
function repairStageIndices(){const seq=state.motion.sequence;for(const marker of state.motion.markers){const idx=seq.stage_ids.indexOf(marker.when.stage_id);if(idx>=0)marker.when.stage_index=idx}seq.wait_after_ticks[seq.stages.length-1]=0;seq.movement_after[seq.stages.length-1]=null;}
function editStage(index,callback){changeMotion((seq,markers)=>{callback(seq,index);repairStageIndices()})}
function wireMotion(){
 $('[data-action=motion-switch]').onclick=()=>{if(state.dirty&&!confirm('未反映の編集内容があります。編集対象を変更しますか？'))return;const key=$('#motion-preset').value,cid=$('#motion-character').value.trim();loadMotion(key,cid)};
 $('[data-action=motion-custom]').onclick=()=>changeMotion(seq=>{seq.action='custom_sequence'});
 $('[data-action=motion-new-preset]').onclick=()=>{if(state.dirty){notice('Presetを複製する前に変更を反映してください。',true);return;}askText('複製','新しいPreset名','custom_attack',v=>attempt(async()=>{const res=await api('/api/motion/preset',{key:v,clone_from:state.motion.key});state.motion=res;state.dirty=false;drawMotion();return true}));};
 $('[data-action=motion-add-stage]').onclick=()=>{if(state.motion.sequence.stages.length>=MOTION_STAGE_LIMIT){notice(`Motion数の上限は${MOTION_STAGE_LIMIT}件です。`,true);return;}return editStage(state.motion.sequence.stages.length,(seq)=>{seq.stages.push('wait');seq.stage_ids.push('stage_'+uuid());seq.wait_after_ticks.push(0);seq.movement_after.push(null)});};
 document.querySelectorAll('[data-stage]').forEach(row=>{const i=Number(row.dataset.stage);row.querySelectorAll('[data-stage-field]').forEach(control=>{control.onchange=()=>{const key=control.dataset.stageField,value=Number(control.value),raw=control.value.trim(),seq=state.motion.sequence,move=seq.movement_after[i];const invalid=key==='wait'?(!raw||!Number.isSafeInteger(value)||value<0):key==='speed'?(!raw||!Number.isFinite(value)||value<=0||value>MOTION_SPEED_LIMIT):['target_x','target_y'].includes(key)?(!raw||!Number.isFinite(value)||Math.abs(value)>MOTION_TARGET_LIMIT):false;if(invalid){control.value=key==='wait'?seq.wait_after_ticks[i]:key==='speed'?move.speed_px_per_tick:move.target[key==='target_x'?0:1];notice(key==='wait'?'待機時間は0以上の整数で入力してください。':key==='speed'?`移動速度は0より大きく${MOTION_SPEED_LIMIT}以下で入力してください。`:`移動先座標は±${MOTION_TARGET_LIMIT}以内で入力してください。`,true);return;}return editStage(i,(seq,index)=>{const field=control.dataset.stageField;if(field==='motion')seq.stages[index]=control.value;else if(field==='wait')seq.wait_after_ticks[index]=int(control.value);else if(field==='move')seq.movement_after[index]=control.checked?{target:[0,0],speed_px_per_tick:4,start_on:'motion_end'}:null;else{const move=seq.movement_after[index];if(!move)return;if(field==='target_x')move.target[0]=num(control.value);else if(field==='target_y')move.target[1]=num(control.value);else if(field==='speed')move.speed_px_per_tick=num(control.value);else if(field==='start_on')move.start_on=control.value}});};});
 for(const action of ['stage-up','stage-down','stage-remove']){const b=row.querySelector(`[data-action=${action}]`);if(b)b.onclick=()=>{editStage(i,seq=>{const fields=['stages','stage_ids','wait_after_ticks','movement_after'];if(action==='stage-remove'){const removed=seq.stage_ids[i];if(state.motion.markers.some(x=>x.when.stage_id===removed)){notice('イベントが参照するMotionは削除前に参照先を変更してください。',true);return}fields.forEach(f=>seq[f].splice(i,1));return}const dest=i+(action==='stage-up'?-1:1);fields.forEach(f=>{const v=seq[f].splice(i,1)[0];seq[f].splice(dest,0,v)})})}}
 });
 function addEvent(type){const seq=state.motion.sequence,intervals=calcMotionIntervals();const current=intervals.find(i=>i.start<=state.motionTick&&state.motionTick<i.next)||intervals[0];if(!current)return;changeMotion((s,markers)=>{markers.push({id:'marker_'+uuid(),type,label:type,target_role:'attacker',track:type,when:{anchor:'stage_start',sequence_id:seq.id,stage_id:current.stage_id,stage_index:current.index,offset_ticks:state.motionTick-current.start},evidence_status:'unverified',approved:false,note:'',settings:type==='voice_request'||type==='se_request'?{voice_identifier:''}:type==='reaction_motion'?{motion:'damage'}:{}})})}
 $('[data-action=motion-add-damage]').onclick=()=>addEvent('damage_number');$('[data-action=motion-add-voice]').onclick=()=>addEvent('voice_request');$('[data-action=motion-add-event]').onclick=()=>modal('イベントを追加',`<div class="field"><label for="new-event-type">種類</label><select id="new-event-type">${labeledOpt(EVENTS,'hit_visual',EVENT_LABELS)}</select></div>`,async host=>{addEvent($('#new-event-type',host).value);return true},'追加');
 document.querySelectorAll('[data-event]').forEach(row=>{const index=Number(row.dataset.event);row.querySelectorAll('[data-event-field]').forEach(control=>control.onchange=()=>changeMotion((seq,markers)=>{const m=markers[index],f=control.dataset.eventField;if(f==='type'){m.type=control.value;m.track=control.value;if(['voice_request','se_request'].includes(m.type))m.settings.voice_identifier||='';if(m.type==='reaction_motion')m.settings.motion||='damage'}else if(f==='label')m.label=control.value;else if(f==='role')m.target_role=control.value;else if(f==='stage_id')m.when.stage_id=control.value;else if(f==='anchor')m.when.anchor=control.value;else if(f==='offset')m.when.offset_ticks=int(control.value);else if(f==='identifier'){if(m.type==='reaction_motion')m.settings.motion=control.value;else m.settings.voice_identifier=control.value}repairStageIndices()}));row.querySelector('[data-action=event-delete]').onclick=()=>changeMotion((seq,markers)=>markers.splice(index,1));row.querySelector('[data-action=event-seek]').onclick=()=>seekMotion(markerTick(state.motion.markers[index],calcMotionIntervals()))});
 $('#motion-range').oninput=e=>seekMotionManual(Number(e.target.value));
 $('[data-action=motion-play]').onclick=playMotion;$('[data-action=motion-pause]').onclick=stopMotion;$('[data-action=motion-prev]').onclick=()=>seekMotionManual(state.motionTick-1);$('[data-action=motion-next]').onclick=()=>seekMotionManual(state.motionTick+1);
 $('[data-action=motion-commit]').onclick=()=>attempt(()=>lockScreen(async()=>{const epoch=routeEpoch;const res=await api('/api/motion/edit',{key:state.motion.key,character_id:state.motion.character_id,sequence:state.motion.sequence,markers:state.motion.markers});if(!currentRoute(epoch,'motion'))return;state.motion=res;state.dirty=false;notice('共通設定・個別設定に変更を反映しました。');drawMotion()}));
 $('[data-action=motion-approve]').onclick=()=>{
  if(state.dirty){notice('変更を反映してから採用してください。',true);return}
  modal('タイミング設定を採用','<p>この設定を現在の調整値として採用します。原作の実測値であることを意味しません。</p>'+field('approval-note','採用根拠・備考（任意）',''),async host=>{
   const res=await api('/api/motion/approve',{key:state.motion.key,character_id:state.motion.character_id,confirmation:'adopt_current_timing',note:$('#approval-note',host).value});
   state.motion=res;drawMotion();notice('現在のPreset設定を採用しました。');return true
  },'採用する');
 };
 $('[data-action=motion-save-project]').onclick=()=>{if(state.dirty){notice('変更を反映してから保存してください。',true);return}askText('モーションプロジェクトを保存','保存先（out/ 以下の .bmtproj.json）','out/battle_motion_project.bmtproj.json',v=>attempt(async()=>{const current=state.motionSavePath===v?state.motionSaveHash:null;const result=await api('/api/motion/save',{path:v,expected_sha256:current,overwrite:!!current});state.motionSavePath=v;state.motionSaveHash=result.sha256;notice('プロジェクトを保存しました。');return true}))};
 $('[data-action=motion-load-project]').onclick=()=>attempt(async()=>{if(state.dirty&&!confirm('未反映の編集内容を破棄してプロジェクトを読み込みますか？'))return;const epoch=routeEpoch,before=JSON.stringify(state.motion);const files=(await readFiles('project')).filter(f=>f.path.endsWith('.bmtproj.json'));if(!currentRoute(epoch,'motion'))return;if(JSON.stringify(state.motion)!==before){notice('読み込み中の編集内容を保持しました。',true);return;}if(!files.length){notice('読み込めるモーションプロジェクトがありません。',true);return;}modal('プロジェクトを読み込む',`<div class="field"><label>プロジェクト</label><select id="motion-load-path">${files.map(f=>`<option value="${esc(f.path)}">${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{const path=$('#motion-load-path',host).value;const res=await api('/api/motion/load',{path});state.motion=res;state.motionSavePath=path;state.motionSaveHash=res.sha256;state.dirty=false;stopMotion();drawMotion();return true},'読み込み')});
 $('[data-action=motion-export]').onclick=()=>{if(state.dirty){notice('変更を反映してから書き出してください。',true);return}askText('Client用JSONを書き出す','出力先','out/battle_motion_timing.json',v=>attempt(async()=>{const result=await api('/api/motion/export',{path:v});notice('JSONを書き出しました。');return true}))};
 $('[data-action=motion-select-asset]').onclick=()=>attempt(async()=>{const epoch=routeEpoch;const files=(await readFiles('motion')).filter(x=>x.path.toLowerCase().endsWith('.exportjson'));if(!currentRoute(epoch,'motion'))return;if(!files.length){notice('./assets/ にExportJsonがありません。',true);return}modal('プレビュー素材を指定',`<div class="field"><label>ExportJson</label><select id="motion-asset-path">${files.map(f=>`<option value="${esc(f.path)}">${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{const report=await api('/api/motion/asset',{path:$('#motion-asset-path',host).value});state.motionAsset=report;state.motionArmature=Object.keys(report.armatures)[0]||'';state.motion.preview_source=$('#motion-asset-path',host).value;drawMotion();notice(report.warnings.length?report.warnings.slice(0,2).join(' / '):'素材を読み込みました。');return true},'読み込み')});
 $('#motion-armature').onchange=e=>{state.motionArmature=e.target.value;drawMotion()};
}
window.addEventListener('keydown',e=>{
 const dialog=$('#modal-host .dialog');
 if(dialog){
  if(e.isComposing)return;
  if(e.key==='Escape'){
   const dismiss=dialog.querySelector('[data-action=cancel]')||dialog.querySelector('[data-draft-close]')||dialog.querySelector('[data-action=submit]');
   if(dismiss&&!dismiss.disabled){e.preventDefault();dismiss.click();}
  }else if(e.key==='Tab'){
   const controls=[...dialog.querySelectorAll('button,input,select,textarea,a[href],summary,[tabindex]')].filter(node=>!node.disabled&&node.tabIndex>=0&&node.getClientRects().length&&getComputedStyle(node).visibility==='visible');
   const first=controls[0],last=controls.at(-1),active=document.activeElement;
   if(!controls.length){e.preventDefault();dialog.focus();}
   else if(!controls.includes(active)||(e.shiftKey&&active===first)||(!e.shiftKey&&active===last)){e.preventDefault();(e.shiftKey?last:first).focus();}
  }else if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='s'){e.preventDefault();}
  return;
 }
 if(e.isComposing||e.defaultPrevented||view.firstElementChild?.inert)return;
 if((e.ctrlKey||e.metaKey)&&!e.altKey&&e.key.toLowerCase()==='k'){e.preventDefault();if(!e.repeat)openToolFinder();return;}
 if(e.key==='F1'){e.preventDefault();if(!e.repeat)openShortcutHelp();return;}
 if(state.route==='scene'&&typeof SceneStudio!=='undefined'&&SceneStudio.keyboard(e))return;
 const control=e.ctrlKey||e.metaKey,key=e.key.toLowerCase(),input=!!e.target.closest('input,select,textarea,[contenteditable]');
 if(control&&key==='s'){
  e.preventDefault();if(input&&document.activeElement?.blur)document.activeElement.blur();
  if(['quest','scene'].includes(state.route)&&state.doc&&state.dirty)attempt(saveDoc);
  else if(state.route==='motion')$('[data-action=motion-save-project]')?.click();
  else if(state.route==='quest_routes')$('[data-action=quest-routes-save]')?.click();
  else if(state.route==='gacha')$('[data-action=gacha-save]')?.click();
  else if(state.route==='character')$('[data-action=character-save]')?.click();
  else if(['skillmaster','abilitymaster','tacticsmaster','offline_itemmaster'].includes(state.route))$('[data-action=master-csv-save]')?.click();
  return;
 }
 if(state.route==='motion'&&!control&&!e.altKey&&['ArrowLeft','ArrowRight'].includes(e.key)&&$('#play-tick')&&e.target.closest('#motion-range,#motion-track,[data-action=motion-play],[data-action=motion-pause],[data-action=motion-prev],[data-action=motion-next]')){
  e.preventDefault();seekMotionManual(state.motionTick+(e.key==='ArrowRight'?1:-1)*(e.shiftKey?10:1));return;
 }
 if(input)return;
 if(control&&(key==='z'||key==='y')&&['quest','scene'].includes(state.route)&&state.doc){
  e.preventDefault();if(key==='y'||e.shiftKey)redoDoc();else undoDoc();return;
 }
 if(state.route==='scene'&&state.doc&&control&&key==='d'){
  e.preventDefault();document.querySelector('[data-action=scene-duplicate]')?.click();return;
 }
 if(!$('#play-tick')||e.target.closest('button,a,summary,[role=button]'))return;
 if(state.route==='motion'&&e.key===' '){e.preventDefault();state.motionPlaying?stopMotion():playMotion();return}
 if(state.route==='motion'&&!control&&!e.altKey&&['ArrowLeft','ArrowRight'].includes(e.key)){
  e.preventDefault();seekMotionManual(state.motionTick+(e.key==='ArrowRight'?1:-1)*(e.shiftKey?10:1));
 }
});
async function startDesktop(){
 if(!window.pywebview?.api){
  await new Promise(resolve=>window.addEventListener('pywebviewready',resolve,{once:true}));
 }
 await init();
}
startDesktop().catch(error=>notice(error.message,true));
