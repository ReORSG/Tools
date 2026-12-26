'use strict';
const assert=require('node:assert/strict');
const {test}=require('node:test');
const {sceneCommand}=require('../scene_artifacts.cjs');
const {setup,toggle,ref,root}=require('./fixture.cjs');

test('preview button requests audio only for its exact registered effect',async()=>{
 const doc=root({});
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const requests=[],notices=[];
 const {editor}=setup(doc,{
  notice(message){notices.push(message);},
  api(query){requests.push(query);return new Promise(()=>{});},
 });
 const button=editor.readEntries().find(entry=>entry.name==='action');
 editor.applyInteraction(button);
 assert.deepEqual(requests,[]);
 button.item.se='Click';
 editor.applyInteraction(button);
 assert.deepEqual(requests,[]);
 assert.match(notices.at(-1),/Click/);
 button.item.se='click';
 editor.applyInteraction(button);
 await new Promise(resolve=>setImmediate(resolve));
 assert.equal(requests.length,1);
 assert.match(requests[0],/click\.wav/);
});

test('audio preview revalidates cached bytes and shares pending requests',async()=>{
 const requests=[];
 const old={sha256:'a'.repeat(64),uri:'data:audio/wav;base64,AA=='};
 const changed={sha256:'b'.repeat(64),uri:'data:audio/wav;base64,AQ=='};
 const responses=[old,{sha256:old.sha256},changed];
 const {editor}=setup(root({}),{api:async query=>{requests.push(query);return responses.shift();}});
 const first=editor.audioPreviewData('assets/effect.wav');
 assert.equal(editor.audioPreviewData('assets/effect.wav'),first);
 assert.equal(await first,old);
 assert.equal(await editor.audioPreviewData('assets/effect.wav'),old);
 assert.equal(await editor.audioPreviewData('assets/effect.wav'),changed);
 assert.equal(requests.length,3);
 assert.ok(!requests[0].includes('known_sha256='));
 assert.ok(requests[1].endsWith('known_sha256='+old.sha256));
});
test('editing an effect source while playback starts discards the old player',async()=>{
 const doc=root({});
 doc.assets.se={click:{file:'./assets/old.wav'}};
 let onStart,finishStart;
 const starting=new Promise(resolve=>{onStart=resolve;});
 class Audio extends EventTarget {
  play(){
   onStart(this);
   return new Promise(resolve=>{finishStart=resolve;});
  }
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{
  Audio,notice(){},state:{route:'scene',doc:{data:doc}},
  document:{addEventListener(){},getElementById(){return null;}},
  api:async()=>({uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)}),
 });
 const pending=editor.playSceneSound('click');
 const player=await starting;
 doc.assets.se.click.file='./assets/new.wav';
 finishStart();
 await pending;
 assert.equal(player.paused,true);
 assert.equal(player.src,'');
});

test('preview keeps music outside the effect limit and releases terminal players',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const players=[];
 class Audio extends EventTarget {
  constructor(uri){super();this.src=uri;this.readyState=3;this.paused=true;players.push(this);}
  play(){this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},
  state:{route:'scene',doc:{data:doc}},
  api:async()=>({uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)}),
 });
 await editor.playSceneSound('theme','bgm');
 await Promise.all(Array.from({length:6},()=>editor.playSceneSound('click')));
 const [music,effect]=players;
 assert.equal(players.length,6);
 assert.equal(music.paused,false);
 effect.dispatchEvent(new Event('error'));
 assert.equal(effect.src,'');
 await editor.playSceneSound('click');
 assert.equal(players.length,7);
 effect.dispatchEvent(new Event('ended'));
 await editor.playSceneSound('click');
 assert.equal(players.length,7);
 assert.equal(music.paused,false);
});

test('preview navigation with no selected BGM keeps music and stops effects',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 doc.assets.se={click:{file:'./assets/click.wav'}};
 const players=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},
  state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>operation==='/api/scene/preview-open'?{data:{...root({}),scene:request.name},layers:root({}).asset_order}:
   {uri:'data:audio/wav;base64,AA==',sha256:'a'.repeat(64)},
 });
 await editor.playSceneSound('theme','bgm');
 await editor.playSceneSound('click');
 const [music,effect]=players;
 assert.equal(music.paused,false);
 assert.equal(effect.paused,false);
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'next'}}},true);
 editor.pruneSceneAudio();
 assert.equal(music.paused,false);
 assert.equal(music.loop,true);
 assert.equal(effect.paused,true);
 editor.returnToEditedPreview();
 assert.equal(music.paused,true);
});
test('preview navigation adopts selected BGM only after preparation succeeds',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 const players=[],attempts=[],notices=[],requests=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){attempts.push(this.muted);this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice:message=>notices.push(message),
  document:{addEventListener(){},getElementById(){return null;}},state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>{
   if(operation==='/api/scene/preview-open'){
    const result=root({},[request.name]);
    result.scene=request.name;
    result.assets.bgm={[request.name]:{file:`./assets/${request.name}.wav`}};
    return {data:result,layers:result.asset_order};
   }
   if(request.name==='broken')throw Error('cannot decode');
   requests.push([request.name,request.playing]);
   const sha256=(['different','expired'].includes(request.name)?'b':'a').repeat(64);
   if(request.playing===sha256){
    if(request.name==='expired')players.at(-1).paused=true;
    return {sha256,retain_bgm:true};
   }
   return {uri:'data:audio/wav;base64,AA==',sha256};
  },
 });
 const open=name=>editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:name}}},true);
 await editor.playSceneSound('theme','bgm');
 await open('same');
 assert.ok(editor.previewOrder().includes(ref('same')));
 assert.equal(players.length,1);
 await open('broken');
 assert.ok(editor.previewOrder().includes(ref('same')));
 assert.match(notices.at(-1),/cannot decode/);
 assert.equal(players[0].paused,false);
 await open('different');
 assert.ok(editor.previewOrder().includes(ref('different')));
 assert.deepEqual(attempts,[true,true]);
 assert.equal(players[0].paused,true);
 assert.equal(players[1].muted,false);
 await open('expired');
 assert.ok(editor.previewOrder().includes(ref('expired')));
 assert.deepEqual(requests.slice(-2),[['expired','b'.repeat(64)],['expired',undefined]]);
 assert.equal(players.length,3);
});
test('an explicit play resumes only the current preview BGM after permission denial',async()=>{
 const doc=root({});
 doc.assets.bgm={theme:{file:'./assets/theme.wav'}};
 let allowPlayback=true,reads=0;
 const players=[];
 class Audio extends EventTarget {
  constructor(){super();this.readyState=3;this.paused=true;players.push(this);}
  play(){if(!allowPlayback)throw new DOMException('Blocked','NotAllowedError');this.paused=false;}
  pause(){this.paused=true;}
 }
 const {editor}=setup(doc,{Audio,setTimeout,clearTimeout,notice(){},
  document:{addEventListener(){},getElementById(){return null;}},state:{route:'scene',doc:{data:doc}},
  api:async (operation,request)=>{
   if(operation==='/api/scene/preview-open'){
    if(request.name==='missing')throw Error('destination unavailable');
    const result=root({},[request.name]);
    result.scene=request.name;
    result.assets.bgm={[request.name]:{file:`./assets/${request.name}.wav`}};
    return {data:result,layers:result.asset_order};
   }
   reads++;
   return {uri:'data:audio/wav;base64,AA==',sha256:(request.name==='theme'?'a':'b').repeat(64)};
  },
 });
 await editor.playSceneSound('theme','bgm');
 allowPlayback=false;
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'next'}}},true);
 assert.ok(editor.previewOrder().includes(ref('next')));
 assert.equal(players[0].paused,false);
 assert.equal(players[1].paused,true);
 await editor.applyInteraction({group:'background',item:{transition:{mode:'normal',scene:'missing'}}},true);
 assert.ok(editor.previewOrder().includes(ref('next')));
 allowPlayback=true;
 await editor.playSelectedPreviewBgm('next');
 assert.equal(reads,2);
 assert.equal(players[0].paused,true);
 assert.equal(players[1].paused,false);
 assert.equal(players[1].muted,false);
});
test('effect references distinguish missing values from malformed and unknown names',()=>{
 const references=[['omitted',{}],['valid',{se:'tap'}],['empty',{se:''}],
  ['unknown',{se:'Tap'}],['null',{se:null}]];
 const result=sceneCommand('effect-reference-issues',[['tap'],references]);
 assert.deepEqual(result,['empty','unknown','null']);
});

test('audio registration edits use the typed scene bridge for background references',async()=>{
 const child={group:'button',name:'child',layer:1,critical:false,prefetch:false,data:{se:'tap'}};
 const doc={...root({owner:toggle(true,[{type:'show',asset:child}])}),version:2,scene:'home'};
 Object.assign(doc.assets,{bgm:{},se:{tap:{file:'./assets/tap.wav'}},background:{main:{button:{se:'tap'}}}});
 const {editor}=setup(doc,{clone:structuredClone,api:async(operation,request)=>{
  let command;
  if(operation==='/api/scene/rename-asset'){
   assert.equal(request.source,'se.tap');
   command='rename-scene-asset';
  }else{
   assert.equal(operation,'/api/scene/delete-assets');
   assert.deepEqual(Array.from(request.selected),['se.confirm']);
   command='delete-scene-assets';
  }
  return sceneCommand(command,request);
 }});
 const renamed=await editor.editSceneAudioRegistration(doc,'se','tap','confirm');
 assert.equal(renamed.assets.background.main.button.se,'confirm');
 assert.equal(renamed.assets.ui['toggle button'].owner.events[0].asset.data.se,'confirm');
 assert.equal(doc.assets.background.main.button.se,'tap');
 const deleted=await editor.editSceneAudioRegistration(renamed,'se','confirm',null);
 assert.equal(deleted.assets.background.main.button.se,undefined);
 assert.equal(deleted.assets.ui['toggle button'].owner.events[0].asset.data.se,undefined);
 assert.deepEqual(Object.keys(deleted.assets.se),[]);
});
