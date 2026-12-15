'use strict';
/* Shared 60-tick Scene preview; all sprite pixels come from Python parsers. */
const MotionStage=(()=>{
 const IMAGE_CACHE_LIMIT=64;
 const cache=new Map();
 let renderToken=0,referenceImage=null,referencePath='';
 const presets={attacker:{x:525,y:325},defender:{x:275,y:155}};
 const imageFor=(path)=>{
  if(!path)return null;
  const found=cache.get(path);
  if(found){cache.delete(path);cache.set(path,found);return found}
  if(cache.size>=IMAGE_CACHE_LIMIT){const oldest=cache.keys().next().value;cache.delete(oldest)}
  const value={status:'loading'};cache.set(path,value);
  bridgeImage(path).then(uri=>{
   const im=new Image();im.onload=()=>{value.status='ready';value.image=im;draw()};
   im.onerror=()=>{value.status='error'};im.src=uri;
  }).catch(err=>{value.status='error';value.reason=err.message});
  return value;
 };
 function layout(){return state.motion?.stage_layout?.parameters||{viewport_size:[800,500],ally_origin:[525,325],enemy_origin:[275,155],basis_x:[57,19],basis_y:[-57,19],foot_anchor:[.5,1],global_scale:1}}
 function position(tick){
  const start=layout().ally_origin||[525,325];const intervals=calcMotionIntervals();
  let previous=start.slice();
  for(const stage of intervals){
   const move=state.motion.sequence.movement_after?.[stage.index];
   if(!move)continue;
   if(tick<stage.moveStart)break;
   const target=move.target;
   if(stage.moveEnd>stage.moveStart&&tick<stage.moveEnd){const fraction=(tick-stage.moveStart)/(stage.moveEnd-stage.moveStart);
    return [previous[0]+(target[0]-previous[0])*fraction,previous[1]+(target[1]-previous[1])*fraction];
   }
   previous=target.slice();
  }
  return previous;
 }
 function reactionAt(tick){
  const intervals=calcMotionIntervals();
  const events=(state.motion?.markers||[]).filter(m=>m.type==='reaction_motion'&&m.target_role==='defender')
   .map(m=>({tick:markerTick(m,intervals),motion:m.settings?.motion||'damage'})).filter(e=>e.tick<=tick).sort((a,b)=>b.tick-a.tick);
  if(!events.length)return {motion:'wait',frame:tick};
  return {motion:events[0].motion,frame:tick-events[0].tick};
 }
 function frameRequest(role,tick){
  if(role==='attacker'){
   if(!state.motion?.preview_source||!state.motionArmature)return null;
   const current=motionAtTick(tick);
   const local=Math.max(0,Math.min(current.duration-1,tick-current.start));
   return `/api/motion/preview?path=${encodeURIComponent(state.motion.preview_source)}&armature=${encodeURIComponent(state.motionArmature)}&motion=${encodeURIComponent(current.motion)}&frame=${local}&width=480&height=360`;
  }
  if(!state.motionDefenderSource||!state.motionDefenderArmature)return null;
  const reaction=reactionAt(tick),length=state.motionDefenderAsset?.armatures?.[state.motionDefenderArmature]?.[reaction.motion]?.duration||1;
  return `/api/motion/preview?path=${encodeURIComponent(state.motionDefenderSource)}&armature=${encodeURIComponent(state.motionDefenderArmature)}&motion=${encodeURIComponent(reaction.motion)}&frame=${Math.min(length-1,reaction.frame)}&width=480&height=360`;
 }
 function worldToCanvas(canvas,coord){return [coord[0],coord[1]]}
 function draw(){
  if(state.route!=='motion')return;
  const canvas=document.getElementById('motion-stage');if(!canvas||!state.motion)return;
  const p=layout();const [width,height]=p.viewport_size||[800,500];
  if(canvas.width!==width||canvas.height!==height){canvas.width=width;canvas.height=height}
  const ctx=canvas.getContext('2d');ctx.fillStyle='#202b37';ctx.fillRect(0,0,width,height);
  if(referencePath){if(!referenceImage||referenceImage.path!==referencePath){
    referenceImage={path:referencePath,status:'loading'};const ref=referenceImage;
    bridgeImage('/api/image?path='+encodeURIComponent(referencePath)).then(uri=>{
     const img=new Image();img.onload=()=>{ref.status='ready';ref.image=img;draw()};img.src=uri;
    }).catch(()=>{ref.status='error'});
   }
   if(referenceImage.status==='ready'){ctx.globalAlpha=.6;ctx.drawImage(referenceImage.image,0,0,width,height);ctx.globalAlpha=1;}
  }
  ctx.save();ctx.strokeStyle='#60758b70';ctx.lineWidth=1;
  for(let x=0;x<=width;x+=Math.max(50,Math.round(width/10))){ctx.beginPath();ctx.moveTo(x,0);ctx.lineTo(x,height);ctx.stroke()}
  for(let y=0;y<=height;y+=Math.max(50,Math.round(height/8))){ctx.beginPath();ctx.moveTo(0,y);ctx.lineTo(width,y);ctx.stroke()}
  const sequences=calcMotionIntervals();for(const stage of sequences){const movement=state.motion.sequence.movement_after?.[stage.index];if(!movement)continue;
   const from=stage.index?state.motion.sequence.movement_after?.slice(0,stage.index).reverse().find(x=>x?.target)?.target||p.ally_origin:p.ally_origin;
   ctx.strokeStyle='#88bfacaa';ctx.lineWidth=2;ctx.setLineDash([7,7]);ctx.beginPath();ctx.moveTo(...from);ctx.lineTo(...movement.target);ctx.stroke();ctx.setLineDash([]);
  }
  const actors=[{role:'defender',pos:p.enemy_origin||[275,155],label:'被弾側',color:'#e7b77b'},
                {role:'attacker',pos:position(state.motionTick),label:'攻撃側',color:'#8ed8b1'}];
  for(const actor of actors){const [x,y]=worldToCanvas(canvas,actor.pos);
   const path=frameRequest(actor.role,state.motionTick),image=path?imageFor(path):null;
   if(image?.status==='ready'){
    const natural=image.image;
    const size=Number(p.global_scale||1)*Math.min(1.25,Math.max(.15,height/600));
    ctx.drawImage(natural,x-natural.width*size/2,y-natural.height*size*.80,natural.width*size,natural.height*size);
   }else{ctx.strokeStyle=actor.color;ctx.strokeRect(x-26,y-90,52,90)}
   ctx.strokeStyle=actor.color;ctx.lineWidth=2;ctx.beginPath();ctx.arc(x,y,6,0,Math.PI*2);ctx.stroke();
   ctx.fillStyle=actor.color;ctx.font='16px sans-serif';ctx.textAlign='center';ctx.fillText(actor.label,x,y+22);
  }
  const events=state.motion.markers.filter(m=>Math.abs(markerTick(m,sequences)-state.motionTick)<=2);
  events.forEach((m,i)=>{ctx.fillStyle='#fbd090';ctx.textAlign='left';ctx.font='17px sans-serif';ctx.fillText(`${EVENT_LABELS[m.type]||m.type}：${m.label}`,16,height-30-i*24)});
  ctx.restore();
  const note=document.getElementById('motion-stage-note');if(note)note.textContent=`${width} × ${height} / ${state.motionTick}f / 仮配置`;
 }
 async function selectDefender(){
  const files=(await readFiles('motion')).filter(f=>/\.exportjson$/i.test(f.path));
  if(!files.length)throw Error('assets/にExportJsonがありません。');
  modal('被弾側の素材',`<div class="field"><label>ExportJson</label><select id="defender-source">${files.map(f=>`<option value="${esc(f.path)}">${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{
   const path=host.querySelector('#defender-source').value;
   const report=await api('/api/motion/inspect',{path});
   state.motionDefenderSource=path;state.motionDefenderAsset=report;
   state.motionDefenderArmature=Object.keys(report.armatures)[0]||'';
   document.getElementById('motion-defender-label').textContent=path.split('/').pop();
   cache.clear();draw();return true;
  },'読込');
 }
 async function editLayout(){
  const current=layout(),fields=[['viewport_size','画面解像度'],['enemy_origin','敵の位置（X,Y）'],['ally_origin','味方の位置（X,Y）'],['basis_x','投影ベクトルX'],['basis_y','投影ベクトルY'],['foot_anchor','足元アンカー']];
  const options=await readFiles('image');
  modal('Stage座標',fields.map(([key,label])=>`<div class="field"><label>${label}</label><div class="field-row"><input type="number" id="layout-${key}-0" step="any" value="${esc(current[key][0])}"><input type="number" id="layout-${key}-1" step="any" value="${esc(current[key][1])}"></div></div>`).join('')+
   field('layout-global_scale','表示倍率',current.global_scale,'number','step="0.05"')+`<div class="field"><label>参照画像</label><select id="motion-reference"><option value="">なし</option>${options.map(f=>`<option value="${esc(f.path)}" ${referencePath===f.path?'selected':''}>${esc(f.path)}</option>`).join('')}</select></div>`,async host=>{
   const parameters={};for(const [key] of fields){parameters[key]=[0,1].map(i=>Number(host.querySelector(`#layout-${key}-${i}`).value));}
   parameters.global_scale=Number(host.querySelector('#layout-global_scale').value);
   const saved=await api('/api/motion/layout',{parameters});
   state.motion.stage_layout=saved;referencePath=host.querySelector('#motion-reference').value;referenceImage=null;
   draw();return true;
  },'適用');
 }
 function mount(){const preview=document.querySelector('.preview-pane');if(!preview)return;
  if(!document.getElementById('motion-stage')){
   preview.insertAdjacentHTML('beforebegin',`<div class="motion-stage-tools">${button('被弾側の素材','motion-defender','ghost mini')}${button('Stage座標','motion-stage-config','ghost mini')}<span id="motion-defender-label" class="muted">被弾側未選択</span><span id="motion-stage-note" class="muted"></span></div><div class="motion-stage-box"><canvas id="motion-stage" width="800" height="500" aria-label="攻撃側と被弾側の同期プレビュー"></canvas></div>`);
   document.querySelector('[data-action=motion-defender]').onclick=()=>attempt(selectDefender);
   document.querySelector('[data-action=motion-stage-config]').onclick=()=>attempt(editLayout);
   preview.style.display='none';
  }
  draw();
 }
 return {draw,mount};
})();
