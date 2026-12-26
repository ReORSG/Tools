function questEnemySpritePath(enemyId){
 const entry=(state.questEnemies.entries||[]).find(item=>item.id===Number(enemyId));
 return entry?.path||'';
}
async function updateQuestSprite(enemyId){
 const image=$('#quest-sprite-preview'),path=questEnemySpritePath(enemyId);
 if(!image)return;
 if(!path){image.removeAttribute('src');image.hidden=true;return}
 try{
  const uri=await bridgeImage(`/api/quest/sprite?path=${encodeURIComponent(path)}&frame=0`);
  if(image.isConnected&&image.dataset.enemyId===String(enemyId)){
   image.src=uri;image.hidden=false;
  }
 }catch(error){
  if(image.isConnected&&image.dataset.enemyId===String(enemyId))image.hidden=true;
  notice('スプライトを表示できません: '+error.message,true);
 }
}
