'use strict';
function openPublicExport(){
 modal('公開データ出力',`<p>正式パスの6種マスターを検証し、Name/Descriptionを含む内容を保持して別ZIPへ保存します。説明文から効果コードを再生成しません。編集用原本を変更しません。</p>${field('public-filename','出力ZIP名（exports/ 配下）','game_data.zip')}<div class="scene-checks"><label><input id="public-quests" type="checkbox"> Quest（初回クリア報酬・分類・表示値と、保存済みQuest遷移辞書を含む）</label><label><input id="public-gacha" type="checkbox"> 常設ガチャ2種を含める</label><label><input id="public-dictionaries" type="checkbox"> 入力素材からClient用13種辞書・SHA-256一覧を生成して同梱</label></div><p class="muted">初回クリア報酬はQuest内のclear_rewardsを検証します。別の報酬JSONは使用しません。正規10進文字列の敵Skillは公開時だけ整数に変換します。</p><p class="muted">ZIPには収録データのgame_assets_manifest.jsonを含めます。完全なReleaseの目録作成、Git公開、Runtime検証は別工程です。既存ZIPは上書きしません。</p>`,async host=>{const result=await api('/api/public-data/export',{filename:$('#public-filename',host).value.trim(),include_quests:$('#public-quests',host).checked,include_gacha:$('#public-gacha',host).checked,include_dictionaries:$('#public-dictionaries',host).checked});notice(`${result.files}ファイルを出力しました: ${result.path}`);return true;},'検証してZIP出力');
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
   const text=`${preview.files.toLocaleString('ja-JP')}件のアセットを確認しました。辞書${preview.changes.length}件を保存します。${existing?`既存の辞書${existing}件は競合確認後に更新します。`:''}`;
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
