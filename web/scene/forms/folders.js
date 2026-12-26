'use strict';
const SceneFolders=(()=>{
 const isPlist=path=>/\.plist$/i.test(path);
 const parent=path=>path.split('/').slice(0,-1).join('/')||'assets';
 const folderUrl=(kind,path)=>'/api/scene/folder?kind='+encodeURIComponent(kind)+'&directory='+encodeURIComponent(path);
 function persist(directory){
  state.sceneAssetDirectory=directory;
  api('/api/ui/preferences',{scene_asset_directory:directory}).catch(error=>notice(error.message,true));
 }
 function controls(wrap){
  const field=name=>wrap.querySelector('[data-dir-'+name+']');
  return {filter:field('filter'),folders:field('folders'),current:field('current'),
   up:field('up'),count:field('count'),format:field('kind')};
 }
 function directoryButton(entry,navigate){
  const button=document.createElement('button');
  button.type='button';button.className='btn mini secondary';
  button.textContent=entry.name+'/';button.dataset.openDir=entry.path;
  button.title=entry.path;button.onclick=()=>attempt(()=>navigate(entry.path,true));
  return button;
 }
 function filterFiles(files,query,format){
  return files.filter(entry=>{
   if(query&&!entry.name.toLocaleLowerCase().includes(query))return false;
   if(!format||format.value==='all')return true;
   return format.value===(isPlist(entry.path)?'atlas':'image');
  });
 }
 function folderSelectorMarkup(selectId,includePlist=false){
  return `<div class="scene-folder-browser" data-browser="${esc(selectId)}">
   <div class="scene-folder-controls"><button type="button" class="btn mini ghost" data-dir-up>上へ</button>
    <strong data-dir-current>assets</strong></div>
   <div data-dir-folders class="scene-folder-list" role="navigation" aria-label="素材フォルダー"></div>
   ${includePlist?'<label class="scene-folder-filter">素材形式<select data-dir-kind><option value="all">すべて（画像・plist）</option><option value="image">画像（UV指定）</option><option value="atlas">plist（スプライトキー）</option></select></label>':''}
   <label class="scene-folder-filter">フォルダー内のファイル名検索<input type="search" data-dir-filter placeholder="ファイル名を検索"></label>
   <select id="${esc(selectId)}" size="7" aria-label="素材ファイル" required></select><small data-dir-count></small>
  </div>`;
 }
 function attachFolderSelector(host,selectId,kind='image',options={}){
  const select=host.querySelector('#'+selectId);
  const {folders,current,up,filter,count,format}=controls(host.querySelector(`[data-browser="${selectId}"]`));
  // Avoid deriving directories from a truncated (1,500-file) global search.
  // Every directory, including empty or non-image-only folders, is discoverable.
  let directory=options.initialDirectory||state.sceneAssetDirectory||'assets',listed=null,generation=0;
  function paint(){
   if(!listed)return;
   const query=filter.value.trim().toLocaleLowerCase();
   current.textContent=directory;current.title=directory;up.disabled=directory==='assets';
   folders.replaceChildren(...listed.directories.map(entry=>directoryButton(entry,navigate)));
   // Directories are never hidden by a file search, including in assets/image/.
   const entries=filterFiles(listed.files,query,format);
   const old=select.value;
   select.replaceChildren(...entries.map(entry=>new Option(entry.name,entry.path)));
   select.value=entries.some(entry=>entry.path===old)?old:(entries[0]?.path||'');
   count.textContent=`${listed.directories.length}フォルダー / ${entries.length}素材`;
   if(old!==select.value)select.dispatchEvent(new Event('change',{bubbles:true}));
  }
  async function navigate(next,persistChoice=true){
   const request=++generation;
   count.textContent='フォルダーを読み込み中…';folders.replaceChildren();select.replaceChildren();select.dispatchEvent(new Event('change',{bubbles:true}));
   try{
    const result=await api(folderUrl(kind,next));
    if(request!==generation||!select.isConnected)return;
    directory=result.directory;listed=result;filter.value='';paint();
    if(persistChoice&&options.persist!==false)persist(directory);
   }catch(error){
    if(request!==generation||!select.isConnected)return;
    if(!persistChoice&&next!=='assets'){await navigate('assets',false);return;}
    count.textContent=error.message;notice(error.message,true);
   }
  }
  up.onclick=()=>{if(directory!=='assets')attempt(()=>navigate(parent(directory)));};
  filter.oninput=paint;if(format)format.onchange=paint;
  attempt(()=>navigate(directory,false));
  return select;
 }

 // Editing an assigned source must never auto-select a search result.
 function attachSourceBrowser(node,id,kind,selected,variant){
  const select=node(id);
  const {filter,folders,current,up,count}=controls(select.closest('.scene-folder-browser'));
  filter.id=id+'-filter';count.id=id+'-count';
  let directory='assets',listed=null,generation=0;
  function selectionLabel(){const path=selected();node(id+'-selected').textContent=path?`設定中：${path}`:'素材を選択してください。';}
  function paint(){
   if(!listed)return;
   const query=filter.value.trim().toLocaleLowerCase(),path=selected();
   const matches=filterFiles(listed.files,query);
   select.replaceChildren();
   for(const f of matches)select.add(new Option(f.name,f.path));
   if(path&&parent(path)===directory&&!listed.files.some(f=>f.path===path)&&(!query||path.split('/').pop().toLocaleLowerCase().includes(query)))select.add(new Option(path.split('/').pop()+'（見つかりません）',path));
   select.value=path||'';
   count.textContent=`${listed.directories.length}フォルダー / ${matches.length}素材`;
   selectionLabel();
  }
  async function navigate(next,persistChoice=false){
   const ticket=++generation,requestedVariant=variant();
   listed=null;directory=next;filter.value='';current.textContent=next;current.title=next;up.disabled=next==='assets';
   count.textContent='フォルダーを読み込み中…';folders.replaceChildren();select.replaceChildren();selectionLabel();
   try{
    const result=await api(folderUrl(kind,next),undefined,{quiet:true});
    if(ticket!==generation||requestedVariant!==variant()||!select.isConnected)return;
    directory=result.directory;listed=result;current.textContent=directory;up.disabled=directory==='assets';
    for(const entry of result.directories)folders.append(directoryButton(entry,navigate));
    paint();
    if(persistChoice)persist(directory);
   }catch(error){
    if(ticket!==generation||requestedVariant!==variant()||!select.isConnected)return;
    if(next!=='assets'){await navigate('assets');return;}
    count.textContent=error.message;
   }
  }
  filter.oninput=paint;up.onclick=()=>{if(directory!=='assets')attempt(()=>navigate(parent(directory),true));};
  return {sync:()=>navigate(selected()?parent(selected()):state.sceneAssetDirectory||'assets'),selectionLabel};
 }
 return {folderSelectorMarkup,attachFolderSelector,attachSourceBrowser,isPlist};
})();
