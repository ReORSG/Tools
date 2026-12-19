'use strict';
function motionDuration(motion){const a=state.motionAsset?.armatures?.[state.motionArmature]?.[motion];return Math.max(1,int(a?.duration,24))}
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
function seekMotion(tick){if(!$('#play-tick')||!state.motion)return;state.motionTick=Math.max(0,Math.min(int(tick),Math.max(1,...calcMotionIntervals().map(i=>i.next))));$('#play-tick').textContent=`${state.motionTick}f`;const slider=$('#motion-range');if(slider)slider.value=state.motionTick;const frame=MotionStage.sample(state.motionTick),interval=frame.attacker;if(interval){renderMotionAsset(interval.motion,interval.frame);const events=frame.active.map(i=>state.motion.markers[i].label);const label=$('#motion-preview-label');if(label)label.textContent=`${interval.motion} / ${state.motionTick-interval.start}f ${events.length?' — '+events.join(', '):''}`;}MotionStage.draw(frame);const playhead=$('#timeline-playhead');if(playhead){const total=Math.max(1,...calcMotionIntervals().map(i=>i.next));playhead.style.left=`${state.motionTick/total*100}%`}}
function seekMotionManual(tick){stopMotion();seekMotion(tick);}
function playMotion(){if(!$('#play-tick')||!state.motion)return;stopMotion();state.motionPlaying=true;let last=performance.now(),fraction=0;const frame=now=>{if(!state.motionPlaying)return;fraction+=(now-last)*60/1000;last=now;const step=Math.floor(fraction);fraction-=step;if(step){const end=Math.max(1,...calcMotionIntervals().map(i=>i.next));if(state.motionTick+step>end){seekMotion(0);stopMotion();return}seekMotion(state.motionTick+step)}state.motionTimer=requestAnimationFrame(frame)};state.motionTimer=requestAnimationFrame(frame)}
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
function repairStageIndices(){
 const result=toolsPreview('motion.preview_repair',{sequence:state.motion.sequence,markers:state.motion.markers});
 state.motion.sequence=result.sequence;state.motion.markers=result.markers;
}
function editStage(index,callback){changeMotion((seq,markers)=>{callback(seq,index);repairStageIndices()})}
function editMotionStage(action,parameters,newIds=[]){
 try{
  const sequence=state.motion.sequence;
  const result=toolsPreview('motion.edit',{project:{sequences:[sequence],markers:state.motion.markers,actors:[]},action,parameters:{sequence_id:sequence.id,...parameters},new_ids:newIds});
  changeMotion(()=>{state.motion.sequence=result.sequences[0];state.motion.markers=result.markers;});
 }catch(error){notice(error.message,true);}
}
function wireMotion(){
 $('[data-action=motion-switch]').onclick=()=>{if(state.dirty&&!confirm('未反映の編集内容があります。編集対象を変更しますか？'))return;const key=$('#motion-preset').value,cid=$('#motion-character').value.trim();loadMotion(key,cid)};
 $('[data-action=motion-custom]').onclick=()=>changeMotion(seq=>{seq.action='custom_sequence'});
 $('[data-action=motion-new-preset]').onclick=()=>{if(state.dirty){notice('Presetを複製する前に変更を反映してください。',true);return;}askText('複製','新しいPreset名','custom_attack',v=>attempt(async()=>{const res=await api('/api/motion/preset',{key:v,clone_from:state.motion.key});state.motion=res;state.dirty=false;drawMotion();return true}));};
 $('[data-action=motion-add-stage]').onclick=()=>editMotionStage('insert_stage',{index:state.motion.sequence.stages.length,motion:'wait'},['stage_'+uuid()]);
 document.querySelectorAll('[data-stage]').forEach(row=>{const i=Number(row.dataset.stage);row.querySelectorAll('[data-stage-field]').forEach(control=>{control.onchange=()=>{const key=control.dataset.stageField,value=Number(control.value),raw=control.value.trim(),seq=state.motion.sequence,move=seq.movement_after[i];const invalid=key==='wait'?(!raw||!Number.isSafeInteger(value)||value<0):key==='speed'?(!raw||!Number.isFinite(value)||value<=0||value>MOTION_SPEED_LIMIT):['target_x','target_y'].includes(key)?(!raw||!Number.isFinite(value)||Math.abs(value)>MOTION_TARGET_LIMIT):false;if(invalid){control.value=key==='wait'?seq.wait_after_ticks[i]:key==='speed'?move.speed_px_per_tick:move.target[key==='target_x'?0:1];notice(key==='wait'?'待機時間は0以上の整数で入力してください。':key==='speed'?`移動速度は0より大きく${MOTION_SPEED_LIMIT}以下で入力してください。`:`移動先座標は±${MOTION_TARGET_LIMIT}以内で入力してください。`,true);return;}return editStage(i,(seq,index)=>{const field=control.dataset.stageField;if(field==='motion')seq.stages[index]=control.value;else if(field==='wait')seq.wait_after_ticks[index]=int(control.value);else if(field==='move')seq.movement_after[index]=control.checked?{target:[0,0],speed_px_per_tick:4,start_on:'motion_end'}:null;else{const move=seq.movement_after[index];if(!move)return;if(field==='target_x')move.target[0]=num(control.value);else if(field==='target_y')move.target[1]=num(control.value);else if(field==='speed')move.speed_px_per_tick=num(control.value);else if(field==='start_on')move.start_on=control.value}});};});
 for(const action of ['stage-up','stage-down','stage-remove']){
  const b=row.querySelector(`[data-action=${action}]`);
  if(b)b.onclick=()=>action==='stage-remove'?editMotionStage('remove_stage',{index:i}):editMotionStage('reorder_stage',{source_index:i,target_index:i+(action==='stage-up'?-1:1)});
 }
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
