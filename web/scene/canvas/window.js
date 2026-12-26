'use strict';

const SceneWindow=(()=>{
 const {clock,writePreviewLayoutInput}=ScenePreviewRuntime;
 // Window scale changes its raster dimensions, not the source frame thickness.
 const WINDOW_MAX_SIDE=8192,WINDOW_MAX_PIXELS=16777216;
 const WINDOW_MODES=['nine','horizontal','vertical'];
 const windowRasters=new WeakMap();
 function windowDimensions(record){
  const core=clock();
  return [core.window_scaled_dimension(Number(record.size?.width),Number(record.sx??1)),
   core.window_scaled_dimension(Number(record.size?.height),Number(record.sy??1))];
 }
 function windowSliceMode(record){return record?.slice_mode===undefined?'nine':record.slice_mode;}
 function windowSliceModeLabel(record){return ({nine:'9スライス',horizontal:'左右3スライス',vertical:'上下3スライス'})[windowSliceMode(record)];}
 const WINDOW_EDGES=['left','right','top','bottom'];
 function windowModeEdges(mode,slice,defaultLeft=1,defaultTop=1){
  const core=clock();
  if(!core.window_mode_edges(WINDOW_MODES.indexOf(mode),...WINDOW_EDGES.map(key=>Number(slice[key])),defaultLeft,defaultTop))return slice;
  return Object.fromEntries(WINDOW_EDGES.map((key,index)=>[key,core.window_mode_edge(index)]));
 }
 function prepareWindow(record,source,raster=false){
  const {size,slice}=record;
  return clock().window_patches(size.width,size.height,record.sx??1,record.sy??1,
    slice.left,slice.right,slice.top,slice.bottom,WINDOW_MODES.indexOf(windowSliceMode(record)),
    Number((record.fill??'repeat')==='repeat'),source?.width??0,source?.height??0,
    raster?WINDOW_MAX_SIDE:0,raster?WINDOW_MAX_PIXELS:0);
 }
 function windowGeometryError(record,source=null){
  const mode=windowSliceMode(record),core=clock();
  const dimensions=source?.width||source?.height?[source.width??0,source.height??0]:null;
  const {size,slice,sx,sy,slice_mode,fill}=record;
  writePreviewLayoutInput(core,JSON.stringify([{size,slice,sx:Number(sx??1),sy:Number(sy??1),slice_mode,fill},dimensions]));
  const issue=core.window_editor_validate();
  if(!issue)return '';
  const messages=['','幅・高さ・分割幅は0〜8192の整数で指定してください。','幅・高さは1〜8192の整数で指定してください。','分割方式が不正です。','描画方式が不正です。','倍率適用後のサイズが1px未満です。',
   ({nine:'9スライスの各分割幅',horizontal:'左右3スライスの左・右分割幅',vertical:'上下3スライスの上・下分割幅'})[mode]+'は1px以上で指定してください。',
   mode==='horizontal'?'左右3スライスでは上・下分割は0にしてください。':'上下3スライスでは左・右分割は0にしてください。',
   '基本サイズ・倍率適用後の'+({nine:'サイズ',horizontal:'幅',vertical:'高さ'})[mode]+'とも中央領域を1px以上確保してください。',
   '元画像の中央領域を1px以上確保してください。','倍率またはスライス画像の描画領域が不正です。'];
  return messages[issue]??messages[10];
 }
 function repeatPattern(ctx,tile,dx,dy,dw,dh){ctx.save();ctx.translate(dx,dy);ctx.fillStyle=ctx.createPattern(tile,'repeat');ctx.fillRect(0,0,dw,dh);ctx.restore();}
 function linearContext(canvas){
  const ctx=canvas.getContext('2d');
  ctx.imageSmoothingEnabled=true;
  ctx.imageSmoothingQuality='low';
  return ctx;
 }
 function scaledTile(source,sx,sy,sw,sh,dw,dh){const tile=document.createElement('canvas');tile.width=Math.max(1,dw);tile.height=Math.max(1,dh);const tc=linearContext(tile);tc.drawImage(source.image,sx,sy,sw,sh,0,0,tile.width,tile.height);return tile;}
 function windowRaster(record,source){
  const error=windowGeometryError(record,source);if(error)throw Error(error);
  if(!prepareWindow(record,source,true))throw Error('プレビューの描画サイズが上限を超えています。');
  const core=clock();
  const w=core.window_output_extent(0),h=core.window_output_extent(1);
  const {left:l,right:r,top:t,bottom:b}=record.slice,mode=windowSliceMode(record),fill=record.fill??'repeat';
  const key=JSON.stringify([w,h,l,r,t,b,fill,mode,source.width,source.height]);
  const cached=windowRasters.get(record);if(cached?.key===key&&cached.source===source.image)return cached.canvas;
  const canvas=document.createElement('canvas');canvas.width=w;canvas.height=h;
  const ctx=linearContext(canvas);
  const count=core.window_patch_count();
  for(let patch=0;patch<count;patch++){
   const [x,y,sw,sh,dx,dy,dw,dh,tw,th]=Array.from({length:10},(_,field)=>core.window_patch_value(patch,field));
   if(tw===dw&&th===dh)ctx.drawImage(source.image,x,y,sw,sh,dx,dy,dw,dh);
   else repeatPattern(ctx,scaledTile(source,x,y,sw,sh,tw,th),dx,dy,dw,dh);
  }
  windowRasters.set(record,{key,source:source.image,canvas});return canvas;
 }
 function windowSourceRecord(record){return {file:record.file,...(record.uv?{uv:record.uv}:{})};}
 return {WINDOW_MAX_SIDE,WINDOW_MODES,WINDOW_EDGES,windowDimensions,windowSliceMode,
  windowSliceModeLabel,windowModeEdges,prepareWindow,windowGeometryError,
  linearContext,windowRaster,windowSourceRecord};
})();
