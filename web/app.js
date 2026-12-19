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
 {title:'マスターデータ', tools:[['character','キャラクターの基本情報と能力値を編集','character CSV'],['skillmaster','スキルの説明・効果を編集','skill CSV'],['abilitymaster','Abilityの説明・効果を編集','ability passive CSV'],['tacticsmaster','タクティクスの説明・効果を編集','tactics CSV'],['offline_itemmaster','アイテムのID・名前・アイコン元ファイル名を編集','offline item CSV']]}
];
const TOOL_ENTRIES=TOOL_GROUPS.flatMap(group=>group.tools);
const NOTIFICATION_HISTORY_LIMIT=50;
const notificationHistory=[];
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
  const entries=searchRows([['home','全ツールを一覧表示','home'],...TOOL_ENTRIES,['public-export','マスターを検証し公開用ZIPを生成','export ZIP']],input.value,([id,description,keywords])=>`${label(id)} ${description} ${keywords}`);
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
   const entries=searchRows(group.tools,input.value,([id,description,keywords])=>`${TITLES[id]} ${description} ${keywords}`);count+=entries.length;
   return entries.length?`<section class="ux-tool-group"><h2>${esc(group.title)}</h2><div class="tool-grid">${entries.map(([id,description])=>`<button type="button" class="tool-card" data-open="${esc(id)}"><h2>${esc(TITLES[id])}</h2><p>${esc(description)}</p></button>`).join('')}</div></section>`:'';
  }).join('')||'<div class="blank">一致するツールがありません。</div>';
  $('#home-tool-count').textContent=`${count} / ${TOOL_ENTRIES.length}件`;
  groups.querySelectorAll('[data-open]').forEach(b=>b.onclick=()=>route(b.dataset.open));
 }
 input.oninput=draw;draw();
 $('[data-action=public-data-export]').onclick=openPublicExport;
}
