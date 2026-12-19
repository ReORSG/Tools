'use strict';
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
 document.body.inert=true;
 try{
  if(!window.pywebview?.api){
   await new Promise(resolve=>window.addEventListener('pywebviewready',resolve,{once:true}));
  }
  [window.__SCENE_PREVIEW_WASM_B64__,window.__TOOLS_PREVIEW_WASM_B64__]=await Promise.all([loadRuntimeModule('scene'),loadRuntimeModule('tools')]);
  await init();
 }finally{document.body.inert=false;}
}
startDesktop().catch(error=>notice(error.message,true));
