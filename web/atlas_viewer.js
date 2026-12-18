'use strict';
/* Atlas overview restored from the supplied plist_texture_viewer.py workflow. */
const AtlasStudio=(()=>{
 let atlasKey='',texture=null,zoom=1,query='',selected='',showFrames=true,showNames=false;
 let armature='',motion='',frame=0,playing=false,playTimer=null,diagnostic=null,lastDraw=0,debugTab='parts';
 let showBounds=false,flipUvX=false,flipUvY=false,flipScreenY=false,hairLayer='original',hiddenBones=new Set(),boneFilter='',frameRequest=0,frameLoading=false,frameQueued=false,lastDiagnostics=0;
 const elem=id=>document.getElementById('atlas-'+id);
 let displayedFrame=null,exporting=false;
 function frameOptions(){return {bounds:showBounds,flip_uv_x:flipUvX,flip_uv_y:flipUvY,flip_screen_y:flipScreenY,hair_layer:hairLayer,hidden_names:[...hiddenBones].sort().join(',')};}
 function frameIdentity(){return JSON.stringify([state.atlas?.path,armature,motion,frameOptions()]);}
 function resetDisplayedFrame(){displayedFrame=null;const b=elem('motion-export');if(b)b.disabled=true;const label=elem('displayed-frame');if(label)label.textContent='表示フレーム：読込中';}
 function loadTexture(path){
  // Reopening a file must read its current texture, including external changes.
  const asset=state.atlas;texture=null;
  bridgeImage('/api/atlas/texture?path='+encodeURIComponent(path)).then(uri=>{
   const img=new Image();img.onload=()=>{if(state.route==='atlas'&&state.atlas===asset){texture=img;draw()}};
   img.src=uri;
  }).catch(err=>{if(state.route==='atlas'&&state.atlas===asset)notice(err.message,true);});
 }
 function draw(){const a=state.atlas,c=elem('sheet');if(!a||!c)return;
   const width=a.image_size[0],height=a.image_size[1],scale=Math.min(1,1600/Math.max(width,height));
   c.width=Math.max(1,Math.round(width*scale));c.height=Math.max(1,Math.round(height*scale));
   const ctx=c.getContext('2d');ctx.clearRect(0,0,c.width,c.height);
   ctx.fillStyle='#273242';ctx.fillRect(0,0,c.width,c.height);
   if(texture)ctx.drawImage(texture,0,0,c.width,c.height);
   for(const f of showFrames?a.frames:[]){
    const active=f.name===selected,x=f.x*scale,y=f.y*scale,w=f.packed_width*scale,h=f.packed_height*scale;
    ctx.strokeStyle=active?'#ffc46b':'#52d8ed';ctx.lineWidth=active?Math.max(2,2/zoom):1;
    ctx.strokeRect(x,y,w,h);
    if((showNames&&zoom>.6)||active){ctx.fillStyle=active?'#ffc46b':'#b5ebf1';ctx.font=`${Math.max(9,12/zoom)}px sans-serif`;ctx.fillText(f.name,x+3,y+13)}
   }
   c.style.width=(c.width*zoom)+'px';c.style.height=(c.height*zoom)+'px';
   const label=elem('zoom-label');if(label)label.textContent=Math.round(zoom*100)+'%';
 }
 function fit(){const c=elem('sheet'),wrap=elem('sheet-wrap');if(!c||!wrap)return;const bounds=wrap.getBoundingClientRect();
  zoom=Math.min(3,Math.max(.05,Math.min((bounds.width-24)/Math.max(c.width,1),(bounds.height-24)/Math.max(c.height,1))));draw();}
 function chooseSprite(name){const a=state.atlas;if(!a)return;selected=name;state.atlasName=name;
  const f=a.frames.find(x=>x.name===name);if(!f)return;
  elem('details').innerHTML=`<div class="atlas-selected-name">${esc(name)} <button type="button" id="atlas-export-sprite" class="btn mini secondary">SpriteをPNG保存</button></div><div class="atlas-sprite-preview"><img alt="選択中のスプライト"></div><dl><dt>元画像サイズ</dt><dd>${f.width} × ${f.height}</dd><dt>格納位置</dt><dd>${f.x}, ${f.y}</dd><dt>格納領域</dt><dd>${f.packed_width} × ${f.packed_height}</dd><dt>トリム位置</dt><dd>${f.trim.join(', ')}</dd><dt>90度回転格納</dt><dd>${f.rotated?'あり':'なし'}</dd></dl>`;
  elem('list').querySelectorAll('[data-sprite]').forEach(x=>{const active=x.dataset.sprite===name;x.classList.toggle('active',active);x.setAttribute('aria-pressed',String(active));});
  elem('export-sprite').onclick=()=>attempt(async()=>{
   const result=await api('/api/viewer/export',{kind:'sprite',path:a.path,name});
   notice(`Spriteを保存しました：${result.path}（${result.width}×${result.height}）`);
  });
  const img=elem('details').querySelector('img');
  bridgeImage(`/api/atlas/sprite?path=${encodeURIComponent(a.path)}&name=${encodeURIComponent(name)}`).then(uri=>{if(img.isConnected&&selected===name)img.src=uri}).catch(err=>{if(img.isConnected)notice(err.message,true);});draw();
 }
 function drawList(){const a=state.atlas;if(!a)return;const host=elem('list');if(!host)return;
  const list=a.frames.filter(x=>matchesSearch(x.name,query));
  elem('sprite-count').textContent=`${list.length} / ${a.frames.length}件`;
  host.innerHTML=list.length?list.map(x=>`<button class="list-item ${x.name===selected?'active':''}" type="button" aria-pressed="${x.name===selected}" data-sprite="${esc(x.name)}">${esc(x.name)}<small>${x.width}×${x.height}${x.rotated?'・回転':''}</small></button>`).join(''):'<div class="blank">該当するSpriteがありません。</div>';
  host.querySelectorAll('[data-sprite]').forEach(b=>b.onclick=()=>chooseSprite(b.dataset.sprite));
 }
 function stop(){playing=false;if(playTimer!==null){clearInterval(playTimer);playTimer=null}const play=elem('motion-play');if(play)play.textContent='再生';}
 function motionNames(){const a=state.atlas;return Object.keys((a.armatures||{})[armature]||{})}
 function maxFrame(){return Math.max(0,(state.atlas?.armatures?.[armature]?.[motion]?.duration||1)-1)}
 function redrawDiagnostics(info){
  const details=elem('motion-details');if(!details||!info)return;
  if(debugTab==='alignment'){
   details.innerHTML=`<pre class="atlas-diagnostic-text">${esc(info.alignment)}</pre>`;
   return;
  }
  if(debugTab==='bones'){
   const bones=info.bones;const previousSearch=details.querySelector('#atlas-bone-search'),focused=previousSearch===document.activeElement,start=focused?previousSearch.selectionStart:null,end=focused?previousSearch.selectionEnd:null,top=details.scrollTop;
   details.innerHTML=`<div class="atlas-bone-filter"><label for="atlas-bone-search">Bone検索</label><input id="atlas-bone-search" placeholder="Bone名で絞り込み" value="${esc(boneFilter)}"></div>
    <table><thead><tr><th>表示</th><th>Bone</th><th>親</th><th>Z</th></tr></thead><tbody>
    ${bones.map(b=>`<tr ${b.name.toLowerCase().includes(boneFilter.toLowerCase())?'':'hidden'}><td><input data-bone-visible="${esc(b.name)}" type="checkbox" ${hiddenBones.has(b.name)?'':'checked'} aria-label="${esc(b.name)} の表示"></td><td>${esc(b.name)}</td><td>${esc(b.parent||'—')}</td><td>${b.z}</td></tr>`).join('')}</tbody></table>`;
   const search=details.querySelector('#atlas-bone-search');
   search?.addEventListener('input',e=>{
    boneFilter=e.target.value;
    // Filter in-place to avoid destroying input focus on each keystroke.
    details.querySelectorAll('[data-bone-visible]').forEach(box=>{
     box.closest('tr').hidden=!box.dataset.boneVisible.toLowerCase().includes(boneFilter.toLowerCase());
    });
   });
   details.querySelectorAll('[data-bone-visible]').forEach(box=>box.onchange=()=>{
    const name=box.dataset.boneVisible;
    if(!box.checked){if(hiddenBones.size>=64||name.includes(',')){
     box.checked=true;notice('表示切替は64個までです。Bone名にカンマを含む場合は指定できません。',true);return;
    }hiddenBones.add(name);
    }else hiddenBones.delete(name);
    resetDisplayedFrame();loadFrame();
   });
   details.scrollTop=top;if(focused){search.focus({preventScroll:true});search.setSelectionRange(start,end);}
   return;
  }
  details.innerHTML=`<table><thead><tr><th>Bone</th><th>Sprite</th><th>位置</th><th>画像</th></tr></thead><tbody>
   ${info.sprites.map(x=>`<tr><td>${esc(x.bone)}</td><td>${esc(x.image)}</td><td>${x.world_x}, ${x.world_y}</td><td>${x.has_image?'表示':'欠落'}</td></tr>`).join('')}</tbody></table>`;
 }
 function updateFrameControls(){
   const frameNode=elem('motion-frame'),range=elem('motion-slider');
   if(frameNode)frameNode.value=String(frame);
   if(range)range.value=String(frame);
 }
 async function loadFrame(){
   const a=state.atlas;
   if(!a||a.kind!=='motion')return;
   updateFrameControls();
   // The renderer is slower than 60fps on many assets. Keep at most one frame
   // request outstanding; render the newest requested frame when it finishes.
   // Discarding every response when the playhead has advanced would freeze playback.
   if(frameLoading){frameQueued=true;return;}
   frameLoading=true;
   const captured=a.path,selectedArmature=armature,selectedMotion=motion,currentFrame=frame;
   const hidden=[...hiddenBones].sort().join(','),request=++frameRequest,identity=frameIdentity(),options=frameOptions();
   const diagnosticDue=!playing||Date.now()-lastDiagnostics>=500;
   try{
     const frameUrl=`/api/viewer/frame?path=${encodeURIComponent(captured)}&armature=${encodeURIComponent(selectedArmature)}&motion=${encodeURIComponent(selectedMotion)}&frame=${currentFrame}&bounds=${showBounds?1:0}&uv_x=${flipUvX?1:0}&uv_y=${flipUvY?1:0}&screen_y=${flipScreenY?1:0}&hair=${hairLayer}&hidden=${encodeURIComponent(hidden)}`;
     const png=await bridgeImage(frameUrl);
     const valid=state.route==='atlas'&&state.atlas===a&&frameIdentity()===identity;
     if(valid&&(!(!playing&&frame!==currentFrame))){
       const img=elem('motion-image');if(img){img.src=png;displayedFrame={kind:'motion',path:captured,armature:selectedArmature,motion:selectedMotion,frame:currentFrame,options};elem('motion-export').disabled=exporting;elem('displayed-frame').textContent=`表示フレーム：${currentFrame}f`;}
     }
     if(valid&&diagnosticDue){
       const info=await api(`/api/viewer/details?path=${encodeURIComponent(captured)}&armature=${encodeURIComponent(selectedArmature)}&motion=${encodeURIComponent(selectedMotion)}&frame=${currentFrame}`);
       if(state.route==='atlas'&&state.atlas===a&&frameIdentity()===identity&&(playing||frame===currentFrame)){
         diagnostic=info;redrawDiagnostics(info);lastDiagnostics=Date.now();
         const counter=elem('bone-hidden-count');if(counter)counter.textContent=hiddenBones.size?`${hiddenBones.size} Bone非表示`:'';
         const warning=elem('motion-status');if(warning)warning.textContent=`${info.sprites.length}パーツ / ${info.bones.length}Bone / 欠落画像 ${info.missing_images.length}件${info.particle_emitters.length?' / Particle '+info.particle_emitters.length+'件':''}`;
       }
     }
   }catch(error){
     if(state.route==='atlas'&&state.atlas===a&&frameIdentity()===identity&&(playing||frame===currentFrame)){
       const info=elem('motion-status');if(info)info.textContent=error.message;
       stop();const play=elem('motion-play');if(play)play.textContent='再生';
     }
   }finally{
     frameLoading=false;
     if(frameQueued){frameQueued=false;if(state.route==='atlas')void loadFrame();}
   }
 }
 function selectMotion(value){stop();motion=value;frame=0;diagnostic=null;elem('motion-details').replaceChildren();resetDisplayedFrame();const a=state.atlas;
   if(!a.armatures?.[armature]?.[motion]){motion=motionNames()[0]||''}
   const slider=elem('motion-slider');if(slider)slider.max=String(maxFrame());
   const select=elem('motion-select');if(select)select.value=motion;
   const length=elem('motion-length');if(length)length.textContent=`/ ${maxFrame()}f`;
   loadFrame();
 }
 function renderMotion(){const a=state.atlas,host=$('#editor');if(!a)return;
   host.classList.add('atlas-studio-host');
   if(a.path!==atlasKey||!a.armatures?.[armature]?.[motion]){stop();hiddenBones.clear();boneFilter='';atlasKey=a.path;armature=Object.keys(a.armatures||{})[0]||'';motion=Object.keys(a.armatures?.[armature]||{})[0]||'';frame=0;diagnostic=null}
   host.innerHTML=`<div class="atlas-shell"><div class="atlas-toolbar"><strong>${esc(a.path.split('/').pop())}</strong><label>Armature <select id="atlas-armature-select">${Object.keys(a.armatures||{}).map(n=>`<option ${n===armature?'selected':''} value="${esc(n)}">${esc(n)}</option>`).join('')}</select></label>
    <label>Motion <select id="atlas-motion-select">${motionNames().map(n=>`<option ${n===motion?'selected':''} value="${esc(n)}">${esc(n)}</option>`).join('')}</select></label><button type="button" class="btn mini secondary" id="atlas-motion-export" disabled>表示フレームをPNG保存</button></div>
    <div class="atlas-diagnostic-options"><label><input type="checkbox" id="atlas-viewer-bounds"> Bone枠</label><label><input type="checkbox" id="atlas-viewer-uv-x"> UV X反転</label><label><input type="checkbox" id="atlas-viewer-uv-y"> UV Y反転</label><label><input type="checkbox" id="atlas-viewer-screen-y"> 画面Y反転</label><label>髪レイヤー <select id="atlas-viewer-hair"><option value="original">元データ</option><option value="swap">入れ替え</option><option value="front">手前</option><option value="back">奥</option></select></label></div><div class="atlas-motion-body"><div class="atlas-motion-stage"><img id="atlas-motion-image" alt="キャラクターのアニメーション"><div class="atlas-motion-controls"><button id="atlas-motion-play" class="btn mini secondary">再生</button><button id="atlas-motion-start" class="btn mini ghost">先頭</button><button id="atlas-motion-prev" class="btn mini ghost">−1f</button><button id="atlas-motion-next" class="btn mini ghost">＋1f</button><input id="atlas-motion-frame" type="number" min="0" max="${maxFrame()}" step="1" value="${frame}" aria-label="フレーム番号"><span id="atlas-motion-length">/ ${maxFrame()}f</span><span id="atlas-displayed-frame" role="status">表示フレーム：読込中</span><input id="atlas-motion-slider" type="range" min="0" max="${maxFrame()}" value="${frame}" aria-label="フレーム位置"></div></div>
    <div class="atlas-motion-diagnostics"><div class="atlas-diagnostic-bar"><button class="btn mini ghost" data-viewer-tab="parts">パーツ</button><button class="btn mini ghost" data-viewer-tab="bones">Bone</button><button class="btn mini ghost" data-viewer-tab="alignment">位置診断</button><button class="btn mini ghost" id="atlas-bone-show-all">Boneを全表示</button><span id="atlas-bone-hidden-count" class="muted"></span></div><div id="atlas-motion-details"></div><div id="atlas-motion-status"></div></div></div>
    <div class="atlas-bottom">論理60fps・元のMotion長を使用・画像未解決は警告で表示${a.warnings?.length?' / 読込警告 '+a.warnings.length+'件':''}</div></div>`;
   resetDisplayedFrame();
   for(const [id,get,set] of [
      ['bounds',()=>showBounds,v=>showBounds=v],['uv-x',()=>flipUvX,v=>flipUvX=v],
      ['uv-y',()=>flipUvY,v=>flipUvY=v],['screen-y',()=>flipScreenY,v=>flipScreenY=v]]){
      const target=elem('viewer-'+id);target.checked=get();target.onchange=e=>{set(e.target.checked);resetDisplayedFrame();loadFrame()};
   }
   elem('viewer-hair').value=hairLayer;elem('viewer-hair').onchange=e=>{hairLayer=e.target.value;resetDisplayedFrame();loadFrame()};
   elem('armature-select').onchange=e=>{stop();armature=e.target.value;motion=Object.keys(a.armatures[armature]||{})[0]||'';frame=0;diagnostic=null;hiddenBones.clear();boneFilter='';renderMotion()};
   elem('motion-select').onchange=e=>selectMotion(e.target.value);
   const seek=(value)=>{if(!Number.isInteger(Number(value)))return;stop();resetDisplayedFrame();frame=Math.max(0,Math.min(maxFrame(),Number(value)));loadFrame()};
   elem('motion-start').onclick=()=>seek(0);elem('motion-prev').onclick=()=>seek(frame-1);elem('motion-next').onclick=()=>seek(frame+1);
   elem('motion-frame').onchange=e=>seek(e.target.value);elem('motion-slider').oninput=e=>seek(e.target.value);
   elem('motion-play').onclick=()=>{if(playing){stop();elem('motion-play').textContent='再生';return}playing=true;elem('motion-play').textContent='停止';
     playTimer=setInterval(()=>{if(!playing||state.route!=='atlas'||state.atlas?.path!==a.path){stop();return}frame=(frame+1)%(maxFrame()+1);loadFrame()},1000/60)};
   host.querySelectorAll('[data-viewer-tab]').forEach(button=>button.onclick=()=>{
    debugTab=button.dataset.viewerTab;redrawDiagnostics(diagnostic);
   });
   elem('motion-export').onclick=()=>attempt(async()=>{
    if(!displayedFrame||exporting)return;
    const snapshot=clone(displayedFrame);exporting=true;elem('motion-export').disabled=true;
    try{const result=await api('/api/viewer/export',snapshot);
     if(state.atlas===a)notice(`${snapshot.frame}fを保存しました：${result.path}（${result.width}×${result.height}）`);
    }finally{exporting=false;const control=elem('motion-export');if(control)control.disabled=!displayedFrame;}
   });
   elem('bone-show-all').onclick=()=>{hiddenBones.clear();resetDisplayedFrame();loadFrame();};
   loadFrame();
 }
 function render(){const a=state.atlas;if(!a)return;if(a.kind==='motion'){renderMotion();return}stop();const host=$('#editor');host.classList.add('atlas-studio-host');
  host.innerHTML=`<div class="atlas-shell"><div class="atlas-toolbar"><strong>${esc(a.path.split('/').pop())}</strong><label><input type="checkbox" id="atlas-frames" checked> 配置枠</label><label><input type="checkbox" id="atlas-labels"> 名前</label><button id="atlas-minus" class="btn mini ghost">−</button><span id="atlas-zoom-label">100%</span><button id="atlas-plus" class="btn mini ghost">＋</button><button id="atlas-fit" class="btn mini secondary">全体表示</button></div>
   <div class="atlas-body"><div class="atlas-list-pane"><input id="atlas-search" placeholder="Spriteを検索" aria-label="Sprite名を検索"><div id="atlas-sprite-count" class="muted ux-file-count" role="status"></div><div id="atlas-list" class="select-list" aria-label="Sprite一覧"></div></div>
    <div id="atlas-sheet-wrap" class="atlas-sheet-wrap"><canvas id="atlas-sheet" aria-label="アトラス全体"></canvas></div>
    <div id="atlas-details" class="atlas-details"></div></div>
   <div class="atlas-bottom">テクスチャ ${esc(a.texture)} · ${a.image_size[0]} × ${a.image_size[1]} · ${a.frames.length} Sprite${a.warnings.length?' · 警告 '+a.warnings.length+'件':''}</div></div>`;
  elem('frames').checked=showFrames;elem('labels').checked=showNames;
  elem('frames').onchange=e=>{showFrames=e.target.checked;draw()};
  elem('labels').onchange=e=>{showNames=e.target.checked;draw()};
  elem('minus').onclick=()=>{zoom=Math.max(.05,zoom/1.25);draw()};
  elem('plus').onclick=()=>{zoom=Math.min(8,zoom*1.25);draw()};
  elem('fit').onclick=fit;elem('search').value=query;
  elem('search').oninput=e=>{query=e.target.value;drawList();elem('list').scrollTop=0;};
  elem('search').onkeydown=e=>{if(e.isComposing)return;if(e.key==='ArrowDown'){const first=elem('list').querySelector('[data-sprite]');if(first){e.preventDefault();first.focus();}}else if(e.key==='Escape'&&query){e.preventDefault();query='';elem('search').value='';drawList();}};
  elem('list').onkeydown=e=>{if(e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;const rows=[...elem('list').querySelectorAll('[data-sprite]')],index=rows.indexOf(e.target);if(index<0)return;const target=e.key==='ArrowUp'?(rows[index-1]||elem('search')):e.key==='ArrowDown'?(rows[index+1]||rows[index]):e.key==='Home'?rows[0]:e.key==='End'?rows.at(-1):null;if(target){e.preventDefault();target.focus();}};
  elem('sheet').addEventListener('click',e=>{
    const rect=elem('sheet').getBoundingClientRect();const x=(e.clientX-rect.left)/rect.width*a.image_size[0],y=(e.clientY-rect.top)/rect.height*a.image_size[1];
    const found=a.frames.filter(f=>f.x<=x&&x<f.x+f.packed_width&&f.y<=y&&y<f.y+f.packed_height)
      .sort((i,j)=>i.packed_width*i.packed_height-j.packed_width*j.packed_height)[0];
    if(found)chooseSprite(found.name);
  });
  if(a.path!==atlasKey){atlasKey=a.path;selected='';query='';elem('search').value='';}texture=null;loadTexture(a.path);
  draw();drawList();
  elem('details').innerHTML='<div class="blank">スプライトを選択してください。</div>';
  if(selected&&a.frames.some(f=>f.name===selected))chooseSprite(selected);
  requestAnimationFrame(fit);
 }
 return {render,stop};
})();
