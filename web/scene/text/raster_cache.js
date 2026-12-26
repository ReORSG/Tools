'use strict';

function createSceneTextRasterCache(request,onSettled){
 const PIXEL_LIMIT=67108864,CONCURRENCY=3;
 const cache=new Map();
 let queue=[],inFlight=0;

 function cancel(job){
  job.status='cancelled';
  job.complete(job);
 }

 function pump(){
  while(inFlight<CONCURRENCY&&queue.length){
   const job=queue.shift();
   if(cache.get(job.key)!==job){cancel(job);continue;}
   inFlight++;
   job.status='loading';
   (async()=>{
    try{
     const data=await request(job.label);
     if(cache.get(job.key)!==job){job.status='cancelled';return;}
     const img=new Image();
     img.src=data.image;
     await img.decode();
     if(cache.get(job.key)!==job){job.status='cancelled';return;}
     let pixels=0;
     for(const raster of cache.values()){
      if(raster.status==='ready')pixels+=raster.width*raster.height;
     }
     if(pixels+data.width*data.height>PIXEL_LIMIT)throw Error('シーンのテキスト描画容量が上限を超えています。');
     Object.assign(job,{status:'ready',image:img,width:data.width,height:data.height});
    }catch(error){
     job.status='error';
     job.reason=error.message;
    }finally{
     job.complete(job);
     inFlight--;
     pump();
     onSettled();
    }
   })();
  }
 }

 function get(key,label){
  const cached=cache.get(key);
  if(cached)return cached;
  const job={
   status:'queued',key,
   label:{text:label.text,font:label.font,font_size:label.font_size,color:label.color,offset_x:0,offset_y:0}
  };
  job.promise=new Promise(resolve=>{job.complete=resolve;});
  cache.set(key,job);
  queue.push(job);
  pump();
  return job;
 }

 function prune(used){
  for(const [key,job] of cache){
   if(used.has(key))continue;
   cache.delete(key);
   if(job.status==='queued')cancel(job);
  }
  queue=queue.filter(job=>cache.get(job.key)===job);
 }

 function reset(){
  for(const job of queue)cancel(job);
  queue=[];
  cache.clear();
 }

 return {get,prune,reset,values:()=>cache.values(),entries:()=>cache.entries()};
}
