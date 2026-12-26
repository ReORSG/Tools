'use strict';

function gachaCandidateMatches(id,names,query){
 return `${id} ${names?.[String(id)]||''}`.toLowerCase().includes(query);
}

function createGachaPickerFilter(assigned){
 let previous;
 return (master,query,unused)=>{
  if(!previous||previous.master!==master||previous.query!==query||previous.unused!==unused){
   const matches=master.ids.filter(id=>(!unused||!assigned.has(id))&&gachaCandidateMatches(id,master.names,query));
   previous={master,query,unused,matches};
  }
  return previous.matches;
 };
}
