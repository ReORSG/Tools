'use strict';
function createSceneUvCanvas({node,normalButton,rectKeys,clearError,fillFields,getInfo,getImage,apply}){
 const {clock}=ScenePreviewRuntime;
 const canvas=node('source-uv-canvas'),ctx=canvas.getContext('2d');
 let drag=null,forceDraw=false,uvZoom=1;
 function setSize(result){
  const overlayScale=normalButton?Math.max(1,512/Math.max(result.preview_width,result.preview_height)):1;
  canvas.width=Math.max(1,Math.round(result.preview_width*overlayScale));canvas.height=Math.max(1,Math.round(result.preview_height*overlayScale));
 }
 function clear(){ctx.clearRect(0,0,canvas.width,canvas.height);}
 function fit(){uvZoom=1;sizeCanvas();}
 const UV_MOVE=8,UV_DRAW=9;
 function uvProjection(left,top,width,height){
  const info=getInfo();
  const core=clock();
  core.preview_uv_projection(info.width,info.height,left,top,width,height);
  return core;
 }
 function sizeCanvas(){
  const info=getInfo();
  if(!info)return;
  const viewport=node('source-uv-viewport');
  if(!viewport)return;
  const maxWidth=Math.max(40,viewport.clientWidth-24), maxHeight=Math.max(40,viewport.clientHeight-24);
  const factor=Math.min(maxWidth/canvas.width,maxHeight/canvas.height)*uvZoom;
  canvas.style.width=`${Math.max(1,Math.round(canvas.width*factor))}px`;
  canvas.style.height=`${Math.max(1,Math.round(canvas.height*factor))}px`;
  node('source-uv-zoom-label').textContent=`${Math.round(uvZoom*100)}%`;
  drawCanvas();
 }
 function drawCanvas(){
  const info=getInfo(),fullImage=getImage();
  if(!info||!fullImage)return;
  clear();
  ctx.imageSmoothingEnabled=!normalButton;ctx.drawImage(fullImage,0,0,canvas.width,canvas.height);
  uvProjection(0,0,canvas.width,canvas.height);
  const {left,top,right,bottom,points}=ScenePreviewRuntime.uvOverlay(info.rect);
  ctx.fillStyle='rgba(7,15,28,0.52)';
  ctx.fillRect(0,0,canvas.width,top);ctx.fillRect(0,bottom,canvas.width,canvas.height-bottom);
  ctx.fillRect(0,top,left,bottom-top);ctx.fillRect(right,top,canvas.width-right,bottom-top);
  const scale=canvas.width/Math.max(1,canvas.getBoundingClientRect().width);
  const line=normalButton?Math.max(.5,1.5*scale):2;ctx.lineWidth=line;ctx.strokeStyle='#ffc56d';if(normalButton)ctx.strokeRect(left,top,Math.max(1,right-left),Math.max(1,bottom-top));else ctx.strokeRect(left+1,top+1,Math.max(1,right-left-2),Math.max(1,bottom-top-2));
  const radius=normalButton?Math.max(.5,4*scale):Math.max(4,Math.min(20,5*scale));
  for(let index=0;index<points.length;index+=2){
   const hx=points[index],hy=points[index+1];
   ctx.fillStyle='#ffcd82';ctx.fillRect(hx-radius,hy-radius,2*radius,2*radius);
   ctx.strokeStyle='#543215';ctx.strokeRect(hx-radius,hy-radius,2*radius,2*radius);}
 }
 function eventPixel(event){
  const box=canvas.getBoundingClientRect(),core=uvProjection(box.left,box.top,box.width,box.height);
  return [core.preview_uv_pointer(event.clientX,event.clientY,0),core.preview_uv_pointer(event.clientX,event.clientY,1)];
 }
 function locateHandle(event){
  const info=getInfo();
  const box=canvas.getBoundingClientRect(),r=info.rect;
  const projection=uvProjection(box.left,box.top,box.width,box.height);
  return projection.preview_uv_handle_pick(...rectKeys.map(key=>r[key]),event.clientX,event.clientY);
 }
 canvas.addEventListener('pointerdown',event=>{
  const info=getInfo();
  if(event.button!==0||!info||drag)return;
  const mode=forceDraw?UV_DRAW:locateHandle(event),start=eventPixel(event);
  if(mode<0||!clock().preview_uv_drag_begin(mode,...rectKeys.map(key=>info.rect[key]),...start))return;
  drag={id:event.pointerId,rect:{...info.rect}};forceDraw=false;canvas.setPointerCapture(event.pointerId);
 });
 canvas.addEventListener('pointermove',event=>{
  const info=getInfo();
  if(!info)return;
  if(!drag){canvas.style.cursor=locateHandle(event)===UV_MOVE?'move':'crosshair';return;}
  if(drag.id!==event.pointerId)return;
  const point=eventPixel(event),core=clock();
  if(!core.preview_uv_drag_update(...point))return;
  info.rect=Object.fromEntries(rectKeys.map((key,index)=>[key,core.preview_uv_drag_value(index)]));
  for(const k of rectKeys)node('source-pixel-'+k).value=info.rect[k];
  drawCanvas();
 });
 function releaseUvDrag(){if(!drag)return;const id=drag.id;drag=null;clock().preview_uv_drag_end();if(canvas.hasPointerCapture(id))canvas.releasePointerCapture(id);}
 async function endDrag(event){if(!drag||drag.id!==event.pointerId)return;releaseUvDrag();
  await apply(getInfo().rect);
 }
 canvas.addEventListener('pointerup',endDrag);
 function cancelDrag(event){if(!drag||drag.id!==event.pointerId)return;const info=getInfo();info.rect=drag.rect;releaseUvDrag();drawCanvas();fillFields({...info,rect:info.rect});}
 canvas.addEventListener('pointercancel',cancelDrag);
 canvas.addEventListener('lostpointercapture',cancelDrag);
 node('source-uv-zoom-in').onclick=()=>{uvZoom=Math.min(8,uvZoom*1.5);sizeCanvas();};
 node('source-uv-zoom-out').onclick=()=>{uvZoom=Math.max(1,uvZoom/1.5);sizeCanvas();};
 node('source-uv-zoom-fit').onclick=fit;
 node('source-uv-viewport').addEventListener('wheel',event=>{
  if(!event.ctrlKey&&!event.altKey)return;
  event.preventDefault();uvZoom=Math.max(1,Math.min(8,uvZoom*(event.deltaY<0?1.25:0.8)));sizeCanvas();
 },{passive:false});
 node('source-uv-redraw').onclick=()=>{forceDraw=true;canvas.style.cursor='crosshair';clearError();};
 return {draw:drawCanvas,release:releaseUvDrag,clear,fit,setSize};
}
