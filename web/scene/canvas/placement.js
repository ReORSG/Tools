'use strict';

const ScenePlacement=(()=>{
 const {clock}=ScenePreviewRuntime;
 function updateIsometric(record,iso,fromWorld,px=record.px,py=record.py){
  if(!iso){record.px=px;record.py=py;return true;}
  const core=clock();
  if(!core.iso_calculate(iso.x,iso.y,iso.z,iso.tile_width,iso.tile_height,Number(iso.snap),
   Number(fromWorld),Number(px??0),Number(py??0)))return false;
  const [x,y,z,outX,outY]=Array.from({length:5},(_,index)=>core.iso_value(index));
  Object.assign(record,{isometric:{...iso,x,y,z},px:outX,py:outY});
  return true;
 }
 function syncIsoFromWorld(record,px,py){return updateIsometric(record,record.isometric,true,px,py);}
 function createIsoAtWorld(px,py){
  const core=clock(),record={px,py};
  const iso={x:0,y:0,z:0,tile_width:core.iso_default_tile(0),tile_height:core.iso_default_tile(1),snap:false};
  if(!updateIsometric(record,iso,true))throw Error('等角座標の範囲外です。');
  return record.isometric;
 }
 return {updateIsometric,syncIsoFromWorld,createIsoAtWorld};
})();
