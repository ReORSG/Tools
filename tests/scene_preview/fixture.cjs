'use strict';
const {editorFixture}=require('../scene_runtime.cjs');

const createEditor=editorFixture(`
 clock,windowRaster,windowGeometryError,drawCanvas,previewHit,groupOffsets,imageFor,
 beginSceneAnimation,stopSceneAnimation:playback.stop,playback,sceneAnimationFrame,frameFor,
 editSceneAudioRegistration,audioPreviewData:audio.audioPreviewData,playSceneSound,
 playSelectedPreviewBgm:audio.playSelectedPreviewBgm,pruneSceneAudio,
 copyAsset,pasteAsset,updateSelection,updateIsometric,nudgePositions,editHandles,layerTree,
 previewSnapshot,switchPreviewToggle,applyInteraction,returnToEditedPreview,
 rewriteAssetReferences,rewriteTargetEvents,renameDocument,planDeletion,planDuplicate,
 planRootOrder,rewriteScrollEventReferences,normalized,clearPreviewPress,
 setPreviewPress:press=>{previewPress=press;}
`);

const show=target=>({type:'show_existing',target});
const hide=target=>({type:'hide',target});
const image=name=>({file:'./assets/'+name+'.png',px:12,py:34,sx:1,sy:1,rotate:0});
const toggle=(on,events=[],group)=>({default:on?'on':'off',events,...(group?{group}:{}),state:{off:image('off'),on:image('on')}});
const ref=(name,kind='image')=>'ui.'+kind+'.'+name;
const root=(toggles,images=['a','b','shared'])=>{
 const ui={image:Object.fromEntries(images.map(name=>[name,image(name)])),
  'toggle button':toggles,button:{action:{state:{idle:image('a'),'on push':image('b')}}},window:{}};
 return {scene:'source',assets:{ui,animation:{effect:{file:'./assets/effect.ExportJson',key:'idle'}}},
  asset_order:[...images.map(name=>ref(name)),...Object.keys(toggles).map(name=>ref(name,'toggle button')),ref('action','button'),'animation.effect'],
  critical:[ref('a')],prefetch:[ref('b')]};
};
const setup=(doc,globals={})=>{
 const {editor,runtime}=createEditor(doc,globals);
 const visible=()=>Array.from(editor.previewSnapshot().entries,e=>e.ref);
 const click=name=>editor.switchPreviewToggle(editor.normalized().find(e=>e.group==='toggle button'&&e.name===name));
 return {editor,visible,click,runtime};
};

module.exports={setup,show,hide,image,toggle,ref,root};
